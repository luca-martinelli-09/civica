//! Le rotte dell'API. Ogni handler entra con `routes!(…)` in due posti insieme: nel router di
//! Laravel (`/api/…`), col percorso e i metodi del suo `#[utoipa::path]`, e nel contratto OpenAPI
//! da cui il frontend genera i tipi. Le chiamate dentro il processo (tool MCP, enti d'esempio)
//! passano dallo stesso router di Laravel (`InProcess`, `Application::into_router`).

use axum::extract::DefaultBodyLimit;
use axum::http::Method;
use laravel::http::layer;
use laravel::http::middleware::{LimitBody, LimitUploads};
use laravel::routing::Router;
use utoipa::__dev::{SchemaReferences, Tags};
use utoipa::openapi::path::{PathItem, Paths};
use utoipa::openapi::{RefOr, schema::Schema};

use crate::*;

pub mod api;

pub use api::openapi;
pub(crate) use api::tenant_openapi;

/// Una registrazione nel router di Laravel, fatta quando Laravel costruisce le rotte.
/// La registrazione di un handler: `tenant` dice se la rotta è di un ente (con la sua transazione).
pub(crate) type Register = Box<dyn FnOnce(&mut Router, bool) + Send>;

/// Le operazioni documentate di un gruppo di handler e gli schemi che usano.
pub(crate) type Documented = (Vec<(String, RefOr<Schema>)>, Paths);

/// I metodi di un percorso, ognuno con l'indicazione se usa la sessione di Laravel.
fn methods(path: &str, item: &PathItem) -> Vec<(Method, bool)> {
    [
        (&item.get, Method::GET),
        (&item.post, Method::POST),
        (&item.put, Method::PUT),
        (&item.patch, Method::PATCH),
        (&item.delete, Method::DELETE),
        (&item.options, Method::OPTIONS),
    ]
    .into_iter()
    .filter_map(|(op, m)| op.as_ref().map(|op| (m, uses_session(path, op))))
    .collect()
}

/// La sessione di Laravel (cookie `sid`) solo dove serve: le rotte che il contratto vuole con la
/// sessione e quelle dell'accesso (`/auth/…`). Le pubbliche (widget nei siti degli enti, biglietti,
/// webhook, chiavi API, MCP) restano senza cookie e senza righe in `sessions`.
fn uses_session(path: &str, op: &utoipa::openapi::path::Operation) -> bool {
    path.starts_with("/auth/")
        || path == "/me"
        || op.security.iter().flatten().any(|requirement| {
            serde_json::to_value(requirement).is_ok_and(|v| v.get("session").is_some())
        })
}

/// Un handler di Laravel col suo `#[utoipa::path]` (`P`): entra nel contratto (`paths`,
/// `schemas`) e nel router di Laravel.
pub(crate) fn document<P, H, T>(
    name: String,
    handler: H,
    paths: &mut Paths,
    schemas: &mut Vec<(String, RefOr<Schema>)>,
) -> Register
where
    P: utoipa::Path + SchemaReferences + for<'t> Tags<'t>,
    H: laravel::routing::Handler<T>,
    T: 'static,
{
    let path = P::path();
    let mut operation = P::operation();
    // il nome della rotta come in Laravel (`persons.index`): unico in tutto il contratto
    operation.operation_id = Some(name);
    let tags = P::tags();
    if !tags.is_empty() {
        let operation_tags = operation.tags.get_or_insert(Vec::new());
        operation_tags.extend(tags.iter().map(ToString::to_string));
    }
    P::schemas(schemas);
    let types = P::methods();

    let mut own = Paths::new();
    own.add_path_operation(&path, types.clone(), operation.clone());
    paths.add_path_operation(&path, types, operation);

    register(own, handler)
}

/// Il nome di una rotta, `risorsa.azione`: la risorsa è il modulo dell'handler (`self` è il modulo
/// che chiama `routes!`).
pub(crate) fn route_name(module: &str, caller: &str, handler: &str) -> String {
    let module = match module {
        "self" => caller.rsplit("::").next().unwrap_or(caller),
        module => module,
    };
    format!("{module}.{handler}")
}

/// La registrazione di un handler nel router di Laravel, col percorso e i metodi del suo
/// `#[utoipa::path]`.
fn register<H, T>(paths: Paths, handler: H) -> Register
where
    H: laravel::routing::Handler<T>,
    T: 'static,
{
    Box::new(move |route, tenant| {
        for (path, item) in paths.paths {
            for (method, session) in methods(&path, &item) {
                // `get` risponde anche a HEAD, come faceva axum
                let registered = if method == Method::GET {
                    route.get(&path, handler.clone())
                } else {
                    route.on(&[method], &path, handler.clone())
                };
                // la sessione fuori dalla transazione dell'ente: si salva anche se la richiesta
                // finisce con un errore che ha annullato la transazione
                match (session, tenant) {
                    (true, true) => registered.middleware((page_session(), in_tenant())),
                    (true, false) => registered.middleware(page_session()),
                    (false, true) => registered.middleware(in_tenant()),
                    (false, false) => registered,
                };
            }
        }
    })
}

/// `routes!(persons::index, persons::store)`: gli handler di un percorso, coi metodi e il percorso
/// del loro `#[utoipa::path]`.
macro_rules! routes {
    ($( $module:ident :: $handler:ident ),+ $(,)?) => {{
        let mut paths = utoipa::openapi::path::Paths::new();
        let mut schemas = Vec::new();
        let mut laravel = Vec::new();
        $(
            let register = utoipa_axum::paste! {
                crate::routes::document::<$module::[<__path_ $handler>], _, _>(
                    crate::routes::route_name(stringify!($module), module_path!(), stringify!($handler)),
                    $module::$handler,
                    &mut paths,
                    &mut schemas,
                )
            };
            laravel.push(register);
        )+
        ((schemas, paths), laravel)
    }};
}
pub(crate) use routes;

/// Un gruppo di rotte documentate.
pub struct Api {
    doc: utoipa::openapi::OpenApi,
    laravel: Vec<Register>,
}

impl Default for Api {
    fn default() -> Self {
        Self::new()
    }
}

impl Api {
    pub fn new() -> Self {
        Self {
            doc: utoipa::openapi::OpenApi::default(),
            laravel: Vec::new(),
        }
    }

    fn with_openapi(openapi: utoipa::openapi::OpenApi) -> Self {
        Self {
            doc: openapi,
            laravel: Vec::new(),
        }
    }

    pub fn routes(mut self, ((schemas, paths), laravel): (Documented, Vec<Register>)) -> Self {
        for (path, item) in paths.paths {
            match self.doc.paths.paths.get_mut(&path) {
                Some(it) => it.merge_operations(item),
                None => {
                    self.doc.paths.paths.insert(path, item);
                }
            }
        }
        self.doc
            .components
            .get_or_insert(utoipa::openapi::Components::new())
            .schemas
            .extend(schemas);
        self.laravel.extend(laravel);
        self
    }

    pub fn merge(mut self, other: Api) -> Self {
        self.doc.merge(other.doc);
        self.laravel.extend(other.laravel);
        self
    }

    /// Corpo fino a `bytes` per queste rotte (file caricati), invece dei 2 MB di sempre.
    pub fn body_limit(mut self, bytes: usize) -> Self {
        let inner = std::mem::take(&mut self.laravel);
        self.laravel.push(Box::new(move |route, tenant| {
            route
                .middleware((
                    LimitBody::bytes(bytes),
                    LimitUploads::bytes(bytes),
                    layer(DefaultBodyLimit::max(bytes)),
                ))
                .group(|route| {
                    for r in inner {
                        r(route, tenant);
                    }
                });
        }));
        self
    }

    fn register(self, route: &mut Router, tenant: bool) {
        for r in self.laravel {
            r(route, tenant);
        }
    }
}

/// Il router di Laravel dell'applicazione, per le richieste fatte dentro il processo (tool MCP):
/// passano dalle stesse rotte e dagli stessi middleware di una richiesta da fuori.
#[derive(Clone)]
pub struct InProcess(pub axum::Router);

/// L'ente della richiesta dal dominio, con la sua transazione (`tenancy::resolve_tenant`).
/// La sessione delle pagine (`StartSession`), ma non per una richiesta con una chiave `gak_`
/// (`actions::api_keys::through`): ogni chiamata lascerebbe una riga in `sessions` e il cookie
/// `sid`, con cui al giro dopo la chiave verrebbe rifiutata («chiave e sessione insieme»).
fn page_session() -> PageSession {
    PageSession
}

struct PageSession;

impl laravel::http::Middleware for PageSession {
    async fn handle(
        &self,
        request: laravel::http::Request,
        next: laravel::http::Next,
    ) -> laravel::Result<laravel::http::Response> {
        if request
            .bearer_token()
            .is_some_and(|t| t.starts_with("gak_"))
        {
            return Ok(next.run(request).await);
        }
        // senza cookie non c'è nessuno da riconoscere: la sessione la apre solo chi sta entrando
        // (`/auth/…`), o ogni richiesta anonima ne lascerebbe una riga
        let entering = request
            .path()
            .trim_start_matches('/')
            .starts_with("api/auth/");
        if !entering && request.header("cookie").is_none() {
            return Ok(next.run(request).await);
        }
        laravel::session::StartSession.handle(request, next).await
    }
}

pub(crate) fn in_tenant() -> impl laravel::http::IntoMiddleware {
    layer(axum::middleware::from_fn(tenancy::resolve_tenant))
}
