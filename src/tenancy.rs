//! Risoluzione dell'ente dal sottodominio e transazioni con l'ente impostato per la RLS.

use std::net::IpAddr;

use crate::State;
use axum::extract::{FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct Tenant {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub default_locale: String,
    /// Verifica in due passaggi obbligatoria per gli account con un ruolo.
    pub require_staff_2fa: bool,
    /// Il back-office si apre da questo dominio: sempre sul sottodominio della piattaforma, sui
    /// domini propri solo se l'ente lo consente (analisi §13.13).
    pub backoffice: bool,
    /// Ente disattivato dalla console: si legge e si esporta, non si modifica.
    pub read_only: bool,
    /// Le famiglie si registrano da sole dal portale.
    pub family_signup: bool,
}

/// Nome host senza porta, in minuscolo.
pub fn host_name(host: &str) -> String {
    host.rsplit_once(':')
        .map_or(host, |(name, _port)| name)
        .to_ascii_lowercase()
}

/// `ente-a.esempio.it:443` con dominio base `esempio.it` → `ente-a`. Un solo livello di sottodominio.
pub fn slug_from_host(host: &str, base_domain: &str) -> Option<String> {
    let host = host_name(host);
    let slug = host.strip_suffix(base_domain)?.strip_suffix('.')?;
    (!slug.is_empty() && !slug.contains('.')).then(|| slug.to_owned())
}

/// L'Host della richiesta come si può rimettere in un link: nome (lettere, cifre, `.`, `-`) e porta
/// solo se numerica. `ente-a.esempio.it:443@altro.it` risolve l'ente ma, copiato in un link, lo
/// manderebbe ad `altro.it`.
pub fn link_host(headers: &axum::http::HeaderMap) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let (name, port) = host.rsplit_once(':').unwrap_or((host, ""));
    let name = name.to_ascii_lowercase();
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
    {
        return String::new();
    }
    match port {
        p if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => format!("{name}:{p}"),
        _ => name,
    }
}

/// Solo la porta di `link_host` (`:5173`, o niente): per i link verso un altro sottodominio.
pub fn link_port(headers: &axum::http::HeaderMap) -> String {
    link_host(headers)
        .rsplit_once(':')
        .map(|(_, p)| format!(":{p}"))
        .unwrap_or_default()
}

/// Origine della richiesta (`https://ente.esempio.it`): l'Host è già stato verificato come dominio
/// dell'ente dalla risoluzione dell'ente, quindi i link non possono puntare altrove.
pub fn origin(headers: &axum::http::HeaderMap, secure: bool) -> String {
    let host = link_host(headers);
    // in HTTPS si risponde solo sulla porta normale: una porta scritta dal client finirebbe nei link
    // (tranne `*.localhost`, che è solo sviluppo)
    let host = match secure && !host.contains("localhost") {
        true => host.split(':').next().unwrap_or_default(),
        false => &host[..],
    };
    format!("{}://{host}", if secure { "https" } else { "http" })
}

tokio::task_local! {
    /// IP del client della richiesta in corso: `begin_as` lo passa al database (`app.ip`) per audit,
    /// sessioni e tentativi di accesso.
    static CLIENT_IP: Option<IpAddr>;
    /// Il back-office non si apre dal dominio della richiesta: i ruoli lì non contano.
    static PORTAL_ONLY: bool;
}

/// L'IP del client, lo stesso di Laravel (`request.ip()`): dietro i proxy fidati (`TRUST_PROXY`,
/// in `app.rs`) l'ultimo indirizzo di `X-Forwarded-For` che non è un proxy fidato, altrimenti
/// l'indirizzo della connessione. Senza connessione (richieste costruite a mano) nessuno.
pub fn client_ip(req: &mut Request) -> Option<IpAddr> {
    let request = laravel::http::Request::from_http(std::mem::take(req));
    let ip = request.ip();
    *req = request.into_http();
    (!ip.is_unspecified()).then_some(ip)
}

/// La richiesta arriva da un dominio dell'ente che apre solo il portale.
pub fn portal_only() -> bool {
    PORTAL_ONLY.try_with(|p| *p).unwrap_or(false)
}

/// Un conteggio o un controllo su tutto l'ente, qualunque cosa veda chi lo chiede: posti, scorte.
/// Il risultato non deve portare dati di chi resta nascosto.
pub async fn unlimited<T>(work: impl AsyncFnOnce() -> Result<T, AppError>) -> Result<T, AppError> {
    use crate::sql::Fetch as _;
    // SQL: impostazioni della transazione
    let reach: String =
        crate::sql::query("select coalesce(current_setting('app.reach', true), '')")
            .scalar_one()
            .await?;
    if reach.is_empty() {
        return work().await;
    }
    crate::sql::query("select set_config('app.reach', '', true)")
        .exec()
        .await?;
    let out = work().await;
    // anche dopo un errore: chi chiama può gestirlo e andare avanti
    let back = crate::sql::query("select set_config('app.reach', $1, true)")
        .bind(reach)
        .exec()
        .await;
    match out {
        Ok(value) => back.map(|_| value).map_err(Into::into),
        Err(e) => Err(e),
    }
}

/// L'IP del client della richiesta in corso (`client_ip`), se c'è.
pub fn request_ip() -> Option<IpAddr> {
    CLIENT_IP.try_with(|ip| *ip).ok().flatten()
}

/// Middleware: ogni richiesta sotto /api appartiene a un ente, risolto prima dell'autenticazione.
pub async fn resolve_tenant(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    // Prima il sottodominio della piattaforma, poi i domini propri attivi (analisi §13.13). Un ente
    // archiviato dalla console non si apre più: 404 come uno che non c'è.
    let slug = slug_from_host(host, &state.base_domain);
    use crate::sql::Fetch as _;
    // SQL: l'ente dal sottodominio o dal dominio proprio attivo (join a sinistra, ordine sul
    // sottodominio), prima di conoscere l'ente
    let tenant = crate::sql::query(
        "select t.id, t.slug, t.name, t.default_locale, t.require_staff_2fa, t.family_signup,
                coalesce(d.allow_backoffice, true) as backoffice, t.status = 'inactive' as read_only
         from platform.tenant t
         left join platform.tenant_domain d on d.tenant_id = t.id and d.host = $2 and d.status = 'active'
         where (t.slug = $1 or d.host is not null) and t.status <> 'archived'
         order by t.slug = $1 desc
         limit 1",
    )
    .bind(slug)
    .bind(host_name(host))
    .optional::<Tenant>()
    .await?
    .ok_or(AppError::TenantNotFound)?;
    // un ente disattivo è in sola lettura: passano le letture e l'accesso
    let path = req.uri().path();
    let path = path.strip_prefix("/api").unwrap_or(path);
    if tenant.read_only && !req.method().is_safe() && !path.starts_with("/auth/") {
        return Err(AppError::TenantReadOnly);
    }
    let tenant_id = tenant.id;
    let portal_only = !tenant.backoffice;
    req.extensions_mut().insert(tenant);
    let mut req = read_body(req, BODY_DEADLINE).await?;
    let ip = client_ip(&mut req);
    // le chiamate interne di un tool hanno già il turno della loro richiesta MCP
    let mcp = req.uri().path().trim_end_matches('/') == "/api/mcp";
    let _turn = match mcp && crate::mcp::current().is_none() {
        true => Some(crate::guard::mcp_turn().await),
        false => None,
    };
    let work = Box::pin(in_request(
        tenant_id,
        ip,
        crate::actions::api_keys::through(req, next),
    ));
    CLIENT_IP
        .scope(ip, PORTAL_ONLY.scope(portal_only, work))
        .await
}

/// Quanto si aspetta il corpo di una richiesta.
const BODY_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);

/// Legge tutto il corpo prima di aprire la transazione: chi lo manda un byte alla volta terrebbe
/// occupata una connessione al database, e bastano pochi client così a finirle per tutti gli enti.
/// La misura massima è quella della rotta, che Laravel ha già messo sul corpo.
async fn read_body(req: Request, deadline: std::time::Duration) -> Result<Request, AppError> {
    let (parts, body) = req.into_parts();
    let refused = |status| AppError::from(laravel::abort_with(status, "request.invalid"));
    let bytes = tokio::time::timeout(deadline, axum::body::to_bytes(body, usize::MAX))
        .await
        .map_err(|_| refused(StatusCode::REQUEST_TIMEOUT))?
        .map_err(|e| {
            let mut causes =
                std::iter::successors(Some(&e as &(dyn std::error::Error + 'static)), |e| {
                    e.source()
                });
            let too_large = causes.any(|e| e.is::<http_body_util::LengthLimitError>());
            refused(if too_large {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            })
        })?;
    Ok(Request::from_parts(parts, axum::body::Body::from(bytes)))
}

/// La richiesta gira in una transazione di Laravel con l'ente impostato: modelli, query builder,
/// regole di validazione e `db::query!` la usano, e la RLS vede solo le righe dell'ente.
/// Un errore (`AppError`, errore di Laravel) annulla le scritture, come il `?` sulle transazioni a
/// mano di prima; una risposta con uno stato d'errore scelta dall'handler no.
async fn in_request(
    tenant: Uuid,
    ip: Option<IpAddr>,
    work: impl Future<Output = Response>,
) -> Result<Response, AppError> {
    // sempre una transazione nuova, anche per le richieste interne dei tool MCP
    let mut tx = laravel::db::default_connection()?
        .outside_transaction()
        .begin()
        .await?;
    settings(&mut tx, tenant, ip).await?;
    let work = Box::pin(work);
    let response = tx.scope(async |_| Ok(work.await)).await?;
    if response
        .extensions()
        .get::<crate::error::Failed>()
        .is_some()
        || response.status().is_server_error()
    {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
    }
    Ok(response)
}

/// Esegue `work` nell'ente, in una transazione sua che si conferma se `work` riesce: job, task
/// pianificati, comandi, test, e dentro una richiesta il lavoro su un altro ente. Usa
/// sempre un'altra connessione, quindi non tocca la transazione della richiesta in corso.
pub async fn run<T, E: From<laravel::Error>>(
    tenant: Uuid,
    work: impl AsyncFnOnce() -> Result<T, E>,
) -> Result<T, E> {
    run_by(tenant, None, None, work).await
}

/// Come `run`, con l'account che agisce o l'operatore della piattaforma come autori (audit).
pub async fn run_by<T, E: From<laravel::Error>>(
    tenant: Uuid,
    account: Option<Uuid>,
    operator: Option<Uuid>,
    work: impl AsyncFnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let mut failed = None;
    let ip = CLIENT_IP.try_with(|ip| *ip).ok().flatten();
    let result = laravel::db::default_connection()?
        .outside_transaction()
        .transaction(async |tx| {
            settings(tx, tenant, ip).await?;
            if let Some(account) = account {
                act_as(account, operator).await?;
            } else if let Some(operator) = operator {
                let operator = operator.to_string();
                laravel::db::query!("select set_config('app.operator_id', {operator}, true)")
                    .select()
                    .await?;
            }
            match work().await {
                Ok(value) => Ok(value),
                Err(e) => {
                    failed = Some(e);
                    Err(laravel::Error::msg("lavoro nell'ente non riuscito"))
                }
            }
        })
        .await;
    match (result, failed) {
        (Ok(value), _) => Ok(value),
        (Err(_), Some(e)) => Err(e),
        (Err(e), None) => Err(e.into()),
    }
}

/// L'ente della transazione in corso (`app.tenant_id`).
pub async fn current() -> laravel::Result<Uuid> {
    use crate::sql::Fetch as _;
    // SQL: la funzione del database che legge `app.tenant_id`
    crate::sql::query("select app_tenant()").scalar_one().await
}

/// L'account che agisce nella transazione dell'ente: l'audit lo registra come autore e le policy
/// `reach` gli nascondono le persone fuori dal suo ruolo. Lo chiama l'autenticazione.
pub async fn act_as(account: Uuid, operator: Option<Uuid>) -> laravel::Result<()> {
    let account = account.to_string();
    let operator = operator.map(|id| id.to_string()).unwrap_or_default();
    // Più invii pianificati possono usare la stessa transazione. La portata precedente
    // non deve restringere la lettura delle assegnazioni del nuovo account.
    laravel::db::query!(
        "select set_config('app.account_id', {account}, true), set_config('app.operator_id', {operator}, true),
                set_config('app.reach','',true)"
    )
    .select()
    .await?;
    // SQL: chi non ha ruoli, o ne ha uno che arriva a tutti, vede tutto (vuoto, come `app_reach`):
    // si decide prima, perché preparare `app_reach` costa 6–7 ms a ogni richiesta
    laravel::db::query!(
        "select set_config('app.reach', case
             when l.roles = 0 or l.everyone then ''
             else coalesce(app_reach(), '') end, true)
         from (select count(*) as roles, coalesce(bool_or(r.reach = 'all'), false) as everyone
               from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
               where ra.account_id = nullif(current_setting('app.account_id', true), '')::uuid
                 and (now() at time zone 'Europe/Rome')::date >= ra.valid_from
                 and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)) l"
    )
    .select()
    .await?;
    Ok(())
}

async fn settings(
    tx: &mut laravel::db::AnyTransaction<'_>,
    tenant: Uuid,
    ip: Option<IpAddr>,
) -> laravel::Result<()> {
    let tenant = tenant.to_string();
    let ip = ip.map(|ip| ip.to_string()).unwrap_or_default();
    // Senza JIT: le nostre query leggono poche righe ma con la RLS e gli `or` hanno stime alte, e
    // PostgreSQL impiegava secondi a compilarne di quelle che girano in 2 ms (incassi di una persona)
    laravel::db::query!(
        tx,
        "select set_config('app.tenant_id', {tenant}, true), set_config('app.ip', {ip}, true),
                set_config('jit', 'off', true)"
    )
    .select()
    .await?;
    // vedi `begin_by`: i piani in cache nati per un altro ente si rifanno
    laravel::db::query!(tx, "discard plans")
        .unprepared()
        .await?;
    Ok(())
}

impl<S: Send + Sync> FromRequestParts<S> for Tenant {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Tenant>()
            .cloned()
            .ok_or(AppError::TenantNotFound)
    }
}

/// L'ente per id (console della piattaforma).
pub async fn by_id(id: Uuid) -> Result<Option<Tenant>, AppError> {
    use crate::sql::Fetch as _;
    // SQL: le stesse colonne calcolate della risoluzione del dominio, sulla tabella della piattaforma
    Ok(crate::sql::query(
        "select t.id, t.slug, t.name, t.default_locale, t.require_staff_2fa, t.family_signup, true as backoffice,
                t.status = 'inactive' as read_only
         from platform.tenant t where t.id = $1",
    )
    .bind(id)
    .optional()
    .await?)
}

/// Una transazione sqlx con un pool proprio in cui la RLS vede solo le righe dell'ente: per i test
/// e gli script che preparano o controllano i dati. L'applicazione usa `run` e la transazione della
/// richiesta.
pub async fn begin(
    pool: &PgPool,
    tenant_id: Uuid,
) -> Result<Transaction<'static, Postgres>, AppError> {
    begin_as(pool, tenant_id, None).await
}

/// Come `begin`, con l'account che agisce: l'audit automatico (migrazione 0011) e gli eventi
/// di dominio lo registrano come autore delle scritture, con l'IP del client.
pub async fn begin_as(
    pool: &PgPool,
    tenant_id: Uuid,
    account_id: Option<Uuid>,
) -> Result<Transaction<'static, Postgres>, AppError> {
    begin_by(pool, tenant_id, account_id, None).await
}

/// Come `begin_as`, con l'operatore della piattaforma che agisce per assistenza: l'audit lo registra.
pub async fn begin_by(
    pool: &PgPool,
    tenant_id: Uuid,
    account_id: Option<Uuid>,
    operator_id: Option<Uuid>,
) -> Result<Transaction<'static, Postgres>, AppError> {
    let mut tx = pool.begin().await?;
    // SQL: le variabili della RLS, sulla transazione appena aperta
    sqlx::query(
        "select set_config('app.tenant_id', $1, true), set_config('app.account_id', coalesce($2, ''), true),
                set_config('app.ip', coalesce($3, ''), true), set_config('app.operator_id', coalesce($4, ''), true)",
    )
    .bind(tenant_id.to_string())
    .bind(account_id.map(|id| id.to_string()))
    .bind(CLIENT_IP.try_with(|ip| *ip).ok().flatten().map(|ip| ip.to_string()))
    .bind(operator_id.map(|id| id.to_string()))
    .execute(&mut *tx)
    .await?;
    // le persone che un ruolo limitato può vedere: le policy `reach` nascondono le altre
    if account_id.is_some() {
        sqlx::query("select set_config('app.reach', coalesce(app_reach(), ''), true)")
            .execute(&mut *tx)
            .await?;
    }
    // I piani in cache della connessione stimano le righe sull'ente per cui sono nati (la RLS
    // legge `app.tenant_id`); una query senza parametri non si ripianifica mai, e un piano fatto
    // per un ente vuoto su un ente con migliaia di rate non finisce più. Si ripianifica qui.
    sqlx::query("discard plans")
        .persistent(false)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Apre un'operazione nella transazione: le sue scritture hanno lo stesso `operation_id`
/// nell'audit e si possono annullare insieme (`undo_operation`).
pub async fn start_operation() -> Result<Uuid, AppError> {
    use crate::sql::Fetch as _;
    // SQL: `set_config` del gancio dell'audit, con la chiave del database
    let id: String =
        crate::sql::query("select set_config('app.operation_id', uuidv7()::text, true)")
            .scalar_one()
            .await?;
    Uuid::parse_str(&id).map_err(|e| AppError::Internal(e.to_string()))
}

/// L'esito del lavoro periodico su un ente: un errore si registra e il giro passa all'ente dopo,
/// così un ente con un dato rotto non ferma scadenze e avvisi di tutti gli altri.
pub fn logged<T: Default>(tenant: Uuid, what: &str, result: Result<T, AppError>) -> T {
    result.unwrap_or_else(|e| {
        tracing::error!(%tenant, error = %e, "{what}");
        T::default()
    })
}

/// Il giorno di oggi in Italia: le scadenze dei nostri enti non cambiano a mezzanotte UTC.
pub async fn today() -> laravel::Result<chrono::NaiveDate> {
    use crate::sql::Fetch as _;
    // SQL: l'ora del database (inizio della transazione) nel fuso italiano
    crate::sql::query("select (now() at time zone 'Europe/Rome')::date")
        .scalar_one()
        .await
}

/// Come `today`, dove non c'è una connessione a portata di mano.
pub fn today_offline() -> chrono::NaiveDate {
    crate::support::time::now_utc()
        .with_timezone(&chrono_tz::Europe::Rome)
        .date_naive()
}

#[cfg(test)]
mod tests {
    use super::{link_host, read_body, slug_from_host};

    /// Un corpo che non arriva mai.
    struct Stalled;

    impl axum::body::HttpBody for Stalled {
        type Data = axum::body::Bytes;
        type Error = std::io::Error;
        fn poll_frame(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
            std::task::Poll::Pending
        }
    }

    #[tokio::test]
    async fn corpo_a_rilento_o_troppo_grande() {
        use axum::body::Body;
        let status = async |body| {
            let req = axum::http::Request::new(body);
            match read_body(req, std::time::Duration::from_millis(50)).await {
                Ok(_) => 200,
                Err(e) => axum::response::IntoResponse::into_response(e)
                    .status()
                    .as_u16(),
            }
        };
        assert_eq!(status(Body::from("{}")).await, 200);
        assert_eq!(status(Body::new(Stalled)).await, 408);
        let large = http_body_util::Limited::new(Body::from(vec![0; 100]), 10);
        assert_eq!(status(Body::new(large)).await, 413);
    }

    #[test]
    fn host_per_i_link() {
        let h = |v: &str| {
            let mut m = axum::http::HeaderMap::new();
            m.insert(axum::http::header::HOST, v.parse().unwrap());
            link_host(&m)
        };
        assert_eq!(h("Ente-A.localhost:5173"), "ente-a.localhost:5173");
        assert_eq!(h("ente-a.esempio.it"), "ente-a.esempio.it");
        assert_eq!(h("ente-a.esempio.it:443@altro.it"), "ente-a.esempio.it");
        assert_eq!(h("altro.it@ente-a.esempio.it"), "");
    }

    #[test]
    fn slug_dal_sottodominio() {
        assert_eq!(
            slug_from_host("ente-a.localhost:5173", "localhost").as_deref(),
            Some("ente-a")
        );
        assert_eq!(
            slug_from_host("Ente-A.Esempio.it", "esempio.it").as_deref(),
            Some("ente-a")
        );
        assert_eq!(slug_from_host("esempio.it", "esempio.it"), None);
        assert_eq!(slug_from_host("a.b.esempio.it", "esempio.it"), None);
        assert_eq!(slug_from_host("ente-aesempio.it", "esempio.it"), None);
        assert_eq!(slug_from_host("ente-a.altro.it", "esempio.it"), None);
        assert_eq!(slug_from_host("", "esempio.it"), None);
    }
}
