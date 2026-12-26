//! Server MCP dell'ente (trasporto Streamable HTTP, `POST /api/mcp`), per assistenti come Claude.
//! Accesso con un token OAuth (`oauth.rs`). I tool non hanno una loro API: richiamano gli handler
//! dell'API dentro il processo con l'account del token, così valgono RLS, permessi, sola lettura
//! dell'ente e audit di sempre. Il consenso dà un livello per area (`actions::oauth::AREAS`): ogni
//! percorso chiamato, anche dai tool comodi, vuole la lettura della sua area per le GET e la
//! scrittura per il resto.
//!
//! Il token vale solo qui: l'estrattore di `CurrentAccount` riconosce le richieste interne dal
//! task-local `CALL`, che una richiesta da fuori non può impostare.

use std::net::SocketAddr;
use std::sync::LazyLock;

use crate::State;
use axum::body::{Body, to_bytes};
use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};

use axum::{Json, Router};
use laravel::container::Inject;
use laravel::db::{self, values};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

use crate::AppState;
use crate::actions::oauth::{AREAS, Grant, Levels, allows, area, issuer};
use crate::tenancy::Tenant;

tokio::task_local! {
    static CALL: Call;
}

/// Richiesta interna fatta per un tool MCP, o con una chiave dell'API.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Call {
    pub account_id: Uuid,
    pub levels: Levels,
}

/// La chiamata MCP in corso, se la richiesta arriva da un tool o con una chiave dell'API
/// (`actions::api_keys::through`).
pub(crate) fn current() -> Option<Call> {
    CALL.try_with(|c| *c).ok()
}

/// `work` come richiesta di `call`: l'account e i livelli per area valgono in `CurrentAccount`.
pub(crate) async fn as_call<F: Future>(call: Call, work: F) -> F::Output {
    CALL.scope(call, work).await
}

/// Richieste al minuto per autorizzazione, come per le chiavi dell'API pubblica.
const RATE_PER_MINUTE: i32 = 120;
/// Oltre, la risposta di un tool si tronca: un assistente non legge di più.
const MAX_TEXT: usize = 100_000;
const PROTOCOLS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
/// Percorsi mai raggiungibili via MCP: accesso e sicurezza dell'account, l'MCP stesso, pagine
/// pubbliche, API a chiave e segnalazioni di tutela.
const BLOCKED: [&str; 10] = [
    "/auth",
    // una chiave creata da qui varrebbe più del consenso dato, anche dopo la sua revoca
    "/api-keys",
    "/oauth",
    "/mcp",
    "/.well-known",
    "/public",
    "/v1",
    "/safeguarding",
    "/safeguarding-reports",
    "/sso",
];

/// Niente flusso dal server né sessioni: ogni POST ha la sua risposta.
pub(crate) async fn no_stream() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}

pub(crate) fn blocked(method: &Method, path: &str) -> bool {
    let under = |p: &str| path == p || path.starts_with(&format!("{p}/"));
    BLOCKED.iter().any(|p| under(p))
        || ((under("/me") || under("/webhooks")) && method != Method::GET)
}

/// 401 o 403 con il puntatore ai metadati: i client MCP rifanno l'autorizzazione da soli.
fn challenge(iss: &str, status: StatusCode, error: Option<&str>) -> Response {
    let mut value =
        format!(r#"Bearer resource_metadata="{iss}/.well-known/oauth-protected-resource""#);
    match error {
        Some("insufficient_scope") => {
            value.push_str(r#", error="insufficient_scope", scope="write""#)
        }
        Some(e) => value.push_str(&format!(r#", error="{e}""#)),
        None => {}
    }
    let mut res = status.into_response();
    if let Ok(v) = HeaderValue::from_str(&value) {
        res.headers_mut().insert(header::WWW_AUTHENTICATE, v);
    }
    res
}

fn rpc_result(id: &Value, result: Value) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response()
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }))
        .into_response()
}

pub(crate) async fn handle(
    State(state): State<AppState>,
    app: Inject<crate::routes::InProcess>,
    tenant: Tenant,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let iss = issuer(&state, &parts.headers);
    let token = parts
        .headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "));
    let Some(token) = token else {
        return challenge(&iss, StatusCode::UNAUTHORIZED, None);
    };
    let grant = match authorize(&state, &tenant, token.trim()).await {
        Ok(Some(g)) => g,
        Ok(None) => return challenge(&iss, StatusCode::UNAUTHORIZED, Some("invalid_token")),
        Err(e) => return e.into_response(),
    };
    match crate::guard::hit(&format!("mcp|{}", grant.id), 60).await {
        Ok(n) if n > RATE_PER_MINUTE => return crate::error::AppError::RateLimited.into_response(),
        Ok(_) => {}
        Err(e) => tracing::error!(error = %e, "limite di frequenza MCP"),
    }
    let Ok(bytes) = to_bytes(body, 1 << 20).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Ok(msg) = serde_json::from_slice::<Value>(&bytes) else {
        return (
            StatusCode::BAD_REQUEST,
            rpc_error(&Value::Null, -32700, "parse error"),
        )
            .into_response();
    };
    // notifiche e risposte del client: nulla da rispondere
    let Some(id) = msg
        .get("id")
        .filter(|_| msg.get("method").is_some())
        .cloned()
    else {
        return StatusCode::ACCEPTED.into_response();
    };
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let ctx = Ctx {
        inner: app.0.clone(),
        parts: &parts,
        grant,
        tenant: tenant.id,
    };
    match msg["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = PROTOCOLS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&PROTOCOLS[1]);
            rpc_result(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "gestionale", "title": tenant.name, "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS,
                }),
            )
        }
        "ping" => rpc_result(&id, json!({})),
        "tools/list" => rpc_result(&id, json!({ "tools": &*TOOLS })),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match ctx.tool(name, &args).await {
                Ok(Outcome::Done { text, error, audit }) => {
                    if let Err(e) = record(&state, &tenant, &grant, name, audit).await {
                        return e.into_response();
                    }
                    rpc_result(
                        &id,
                        json!({ "content": [{ "type": "text", "text": text }], "isError": error }),
                    )
                }
                Ok(Outcome::Denied(message)) => {
                    if let Err(e) =
                        record(&state, &tenant, &grant, name, json!({ "status": 403 })).await
                    {
                        return e.into_response();
                    }
                    let mut res =
                        challenge(&iss, StatusCode::FORBIDDEN, Some("insufficient_scope"));
                    *res.body_mut() = Body::from(
                        json!({ "jsonrpc": "2.0", "id": id,
                                "error": { "code": -32001, "message": message } })
                        .to_string(),
                    );
                    res.headers_mut().insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/json"),
                    );
                    res
                }
                Err(message) => rpc_error(&id, -32602, &message),
            }
        }
        _ => rpc_error(&id, -32601, "method not found"),
    }
}

const INSTRUCTIONS: &str = "Gestionale di un'associazione (soci, iscrizioni, rate, eventi). \
Per cose comuni ci sono tool dedicati; per il resto list_operations trova l'operazione, \
describe_operation ne dà i parametri, read_operation (GET) e write_operation (il resto) la eseguono con i permessi dell'account.

Errori: {\"error\": {\"code\", \"detail\"}}; la validazione aggiunge \"fields\" col codice di ogni campo.

Ricette:
- Ammettere un socio: POST /persons (con custom per i campi aggiuntivi), poi POST /memberships \
(tipo, categoria, ammissione, delibera); le quote dopo, come sotto.
- Il libro soci a pagine: GET /members (page, per_page, filtri); GET /memberships dà tutto in una volta.
- Archiviare una persona (esce dall'anagrafica, resta tutto): PUT /persons/{person}/archive; \
DELETE la ripristina; GET /persons?archived=true le elenca. Tag: PUT /persons/{person}/tags, \
GET /person-tags quelli in uso, GET /persons?tag= per filtrare; in query_data tags di persons.
- Registrare la quota pagata: POST /memberships/{membership}/fees con paid_on, amount_cents e \
method. Se il giorno è già coperto (un rinnovo, un import) la quota si collega a quel periodo; \
se quel periodo ha già la sua quota la risposta è 409 membership.period_charged. Per un periodo \
che si conosce: POST /memberships/{membership}/periods/{period}/charge.
- Socio esente dalla quota di un periodo: PUT /memberships/{membership}/periods/{period}/exemption \
con reason e ref; in query_data membershipPeriods ha feeStatus (paid, due, exempt).
- Rinnovare più soci lo stesso giorno: POST /memberships/renewal; salta chi è già coperto.
- Consensi da un modulo firmato: POST /persons/{person}/consents/batch con given_on, channel \
(paper, online_external, email, import, desk), document_id facoltativo e consents [{notice_id, \
granted}], tutti o nessuno; una casella vuota è granted false (stato denied). In query_data \
consents mostra l'ultimo atto per persona, entità e tipo. Per il consenso valido usa effectiveStatus ed effectiveGranted. Ultimo atto: consents?$filter=kind eq 'images' and \
status eq 'denied'.
- Correggere un'informativa pubblicata: POST /notices/{notice}/draft (copia in bozza con la \
versione successiva), PATCH /notices/{notice} con replacements [{old, new}], poi \
POST /notices/{notice}/publication.
- Campi aggiuntivi di un socio (gruppi con entity membership): PUT /memberships/{membership}/custom \
con values; null toglie un valore. In query_data sono custom/<chiave> di memberships.
- La stessa modifica su molti record: POST /bulk-changes con entity, action, values e ids oppure \
filter (il $filter di query_data) \
oppure all; risponde l'anteprima (prima e dopo, saltati e perché). Si esegue con \
POST /bulk-changes/{change}/run entro 15 minuti, solo sugli id dell'anteprima; si annulla con \
POST /bulk-changes/{change}/reversal; GET /bulk-changes è la cronologia. Azioni: memberships \
set_category (category), set_custom (i campi), set_status (code di uno stato manuale che non chiude \
il rapporto, reason, ref); persons set_custom, set_archived (archived true o false), add_tag e \
remove_tag (tag), request_review (reason: la persona rivede i dati nel portale; salta chi non ha \
accesso, data_review.unreachable; notify true la avvisa per email all'esecuzione, chi non si \
raggiunge ha reason data_review.not_notified). Scritture diverse per riga: write_operations con una key per riga.
- Correggere uno stato: PUT /memberships/{membership}/status con code e reason \
(senza code torna al calcolo automatico).
- Importare soci o persone da un file: import_file carica il file e propone l'abbinamento delle \
colonne, POST /imports/{import}/runs con dry_run true dà il report, poi con dry_run false importa. \
Un import si annulla con POST /imports/{import}/reversal.";

async fn authorize(
    _state: &AppState,
    _tenant: &Tenant,
    token: &str,
) -> Result<Option<Grant>, crate::error::AppError> {
    let grant = crate::actions::oauth::bearer(token).await?;
    Ok(grant)
}

/// Una riga `mcp` nel registro per ogni chiamata a un tool.
async fn record(
    _state: &AppState,
    tenant: &Tenant,
    grant: &Grant,
    tool: &str,
    mut detail: Value,
) -> Result<(), crate::error::AppError> {
    detail["tool"] = json!(tool);
    // resta anche se la risposta è un errore: fuori dalla transazione della richiesta
    crate::tenancy::run(tenant.id, async || {
        db::table("audit_log")
            .insert(values! {
                account_id: grant.account_id,
                ip: db::raw!("nullif(current_setting('app.ip', true), '')"),
                action: "mcp",
                entity: "oauth_grant",
                entity_id: grant.id,
                after: detail,
            })
            .await
    })
    .await?;
    Ok(())
}

/// Il corpo di una richiesta interna.
enum Payload<'a> {
    Json(&'a Value),
    Bytes(Vec<u8>),
}

/// Il percorso del contratto (`/persons/{person}`) che corrisponde a uno con i valori.
fn template_of(path: &str) -> Option<&'static str> {
    let segments: Vec<&str> = path.split('/').collect();
    let paths = SPEC["paths"].as_object()?;
    // a parità di forma vince il percorso con meno segnaposto (`/memberships/renewal`)
    paths
        .keys()
        .filter(|p| {
            let template: Vec<&str> = p.split('/').collect();
            template.len() == segments.len()
                && template
                    .iter()
                    .zip(&segments)
                    .all(|(t, s)| t == s || t.starts_with('{'))
        })
        .min_by_key(|p| p.matches('{').count())
        .map(String::as_str)
}

/// L'operazione vuole il file così com'è (`application/octet-stream`), non JSON.
fn wants_bytes(method: &Method, path: &str) -> bool {
    template_of(path).is_some_and(|t| {
        SPEC["paths"][t][method.as_str().to_lowercase()]["requestBody"]["content"]
            .get("application/octet-stream")
            .is_some()
    })
}

/// Metodo e parametri della query che il contratto non prevede: chi usa l'API crederebbe attivo un
/// filtro che il gestionale ignora.
fn unexpected(method: &Method, path: &str, query: &Value) -> Option<String> {
    let item = &SPEC["paths"][template_of(path)?];
    let op = &item[method.as_str().to_lowercase()];
    if op.is_null() {
        let allowed: Vec<String> = item
            .as_object()?
            .keys()
            .filter(|k| *k != "parameters")
            .map(|k| k.to_uppercase())
            .collect();
        return Some(format!(
            "HTTP 405: {path} ammette solo {}",
            allowed.join(", ")
        ));
    }
    let known: Vec<&str> = op["parameters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["in"] == "query")
        .filter_map(|p| p["name"].as_str())
        .collect();
    let unknown: Vec<&str> = query
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, _)| k.as_str())
        .filter(|k| !known.contains(k))
        .collect();
    (!unknown.is_empty()).then(|| {
        format!(
            "HTTP 400: parametri sconosciuti {}; ammessi: {}",
            unknown.join(", "),
            if known.is_empty() {
                "nessuno".into()
            } else {
                known.join(", ")
            }
        )
    })
}

enum Outcome {
    Done {
        text: String,
        error: bool,
        audit: Value,
    },
    /// Il consenso non dà il livello che serve nell'area del percorso.
    Denied(String),
}

struct Ctx<'a> {
    inner: Router,
    parts: &'a axum::http::request::Parts,
    grant: Grant,
    tenant: Uuid,
}

/// Righe di `write_operations` di un ente in dieci minuti.
const MAX_WRITES: i32 = 3000;
/// Scritture al massimo in una chiamata di `write_operations`.
const MAX_BATCH: usize = 100;

/// Lo stato di una chiave di `write_operations`.
enum KeyState {
    /// Nuova: la scrittura si fa.
    Fresh,
    /// Già riuscita: la sua risposta.
    Done(u16, Value),
    /// Un'altra chiamata con la stessa chiave non ha ancora finito.
    Running,
}

impl Ctx<'_> {
    /// Richiesta interna all'API con l'account del token; restituisce stato e JSON.
    async fn call(
        &self,
        method: Method,
        path: &str,
        query: &str,
        body: Option<Payload<'_>>,
    ) -> (u16, Value) {
        // le rotte di Laravel stanno sotto `/api`, i percorsi del contratto no
        let uri = if query.is_empty() {
            format!("/api{path}")
        } else {
            format!("/api{path}?{query}")
        };
        let mut req = Request::builder().method(method).uri(uri);
        // stesso ente e stesso IP (per l'audit) della richiesta MCP
        for name in [
            header::HOST,
            header::HeaderName::from_static("x-forwarded-for"),
        ] {
            for value in self.parts.headers.get_all(&name) {
                req = req.header(&name, value);
            }
        }
        let mut req = match body {
            Some(Payload::Json(b)) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            Some(Payload::Bytes(b)) => req
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .body(Body::from(b)),
            None => req.body(Body::empty()),
        }
        .expect("richiesta interna valida");
        if let Some(info) = self.parts.extensions.get::<ConnectInfo<SocketAddr>>() {
            req.extensions_mut().insert(*info);
        }
        let call = Call {
            account_id: self.grant.account_id,
            levels: self.grant.levels,
        };
        let res = CALL
            .scope(call, Box::pin(self.inner.clone().oneshot(req)))
            .await
            .unwrap_or_else(|never| match never {});
        let status = res.status().as_u16();
        let kind = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let bytes = to_bytes(res.into_body(), 20 << 20)
            .await
            .unwrap_or_default();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or_else(
                |_| json!({ "content_type": kind, "bytes": bytes.len(), "note": "risposta non JSON: si scarica dal gestionale" }),
            )
        };
        (status, value)
    }

    /// Una riga di `write_operations`: la scrittura (con `write_operation`), una volta sola per
    /// chiave. La chiave resta solo se la scrittura riesce: dopo un errore si può riprovare.
    async fn batch_row(&self, call: &Value) -> Result<Value, crate::error::AppError> {
        let key = call["key"]
            .as_str()
            .map(str::trim)
            .filter(|k| !k.is_empty());
        if let Some(key) = key {
            if key.len() > 200 {
                return Ok(
                    json!({ "key": key, "ok": false, "error": "key: al massimo 200 caratteri" }),
                );
            }
            match self.claim(key).await? {
                KeyState::Fresh => {}
                KeyState::Done(status, value) => {
                    return Ok(
                        json!({ "key": key, "ok": true, "status": status, "replayed": true, "result": value }),
                    );
                }
                KeyState::Running => {
                    return Ok(
                        json!({ "key": key, "ok": false, "error": "una scrittura con la stessa chiave è in corso" }),
                    );
                }
            }
        }
        let outcome = Box::pin(self.tool("write_operation", call)).await;
        let (status, ok, result) = match outcome {
            Ok(Outcome::Done { text, error, audit }) => {
                let status = audit["status"].as_u64().unwrap_or(400) as u16;
                let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
                (status, !error, value)
            }
            Ok(Outcome::Denied(message)) => (403, false, Value::String(message)),
            Err(message) => (400, false, Value::String(message)),
        };
        if let Some(key) = key {
            self.settle(key, ok.then_some((status, &result))).await?;
        }
        Ok(if ok {
            json!({ "key": key, "ok": true, "status": status, "result": result })
        } else {
            json!({ "key": key, "ok": false, "status": status, "error": result })
        })
    }

    /// Prenota la chiave, fuori dalla transazione della richiesta: resta anche se la richiesta MCP
    /// finisce con un errore.
    async fn claim(&self, key: &str) -> Result<KeyState, crate::error::AppError> {
        use crate::sql::Fetch as _;
        let account = self.grant.account_id;
        Ok(crate::tenancy::run(self.tenant, async || {
            let fresh: Option<String> = crate::sql::query(
                "insert into mcp_call_key (account_id, key) values ($1, $2)
                 on conflict do nothing returning key",
            )
            .bind(account)
            .bind(key)
            .scalar_optional()
            .await?;
            if fresh.is_some() {
                return Ok::<_, laravel::Error>(KeyState::Fresh);
            }
            let (status, response): (Option<i32>, Option<Value>) = crate::sql::query(
                "select status, response from mcp_call_key where account_id = $1 and key = $2",
            )
            .bind(account)
            .bind(key)
            .one()
            .await?;
            Ok(match status {
                Some(s) => KeyState::Done(s as u16, response.unwrap_or(Value::Null)),
                None => KeyState::Running,
            })
        })
        .await?)
    }

    /// Chiude la chiave: la risposta se la scrittura è riuscita, altrimenti la toglie.
    async fn settle(
        &self,
        key: &str,
        done: Option<(u16, &Value)>,
    ) -> Result<(), crate::error::AppError> {
        use crate::sql::Fetch as _;
        let account = self.grant.account_id;
        crate::tenancy::run(self.tenant, async || {
            match done {
                Some((status, value)) => {
                    // un segreto si mostra una volta: la risposta ripetuta non lo ha
                    let mut value = value.clone();
                    if let Some(map) = value.as_object_mut() {
                        map.retain(|k, _| k != "secret" && k != "token");
                    }
                    crate::sql::query(
                        "update mcp_call_key set status = $3, response = $4 where account_id = $1 and key = $2",
                    )
                    .bind(account)
                    .bind(key)
                    .bind(i32::from(status))
                    .bind(crate::sql::Jsonb(&value))
                    .exec()
                    .await?
                }
                None => {
                    crate::sql::query("delete from mcp_call_key where account_id = $1 and key = $2")
                        .bind(account)
                        .bind(key)
                        .exec()
                        .await?
                }
            };
            Ok::<_, laravel::Error>(())
        })
        .await?;
        Ok(())
    }

    /// Il rifiuto, se il consenso non copre il metodo sul percorso.
    fn denied(&self, method: &Method, path: &str) -> Option<Outcome> {
        (!allows(&self.grant.levels, method, path)).then(|| {
            let need = if method.is_safe() {
                "lettura"
            } else {
                "scrittura"
            };
            Outcome::Denied(format!(
                "serve l'accesso in {need} all'area {}",
                AREAS[area(path)].0
            ))
        })
    }

    /// GET interna per i tool comodi.
    async fn get(&self, path: &str, query: &str) -> Outcome {
        if let Some(no) = self.denied(&Method::GET, path) {
            return no;
        }
        let (status, value) = self.call(Method::GET, path, query, None).await;
        done("GET", path, status, value)
    }

    async fn tool(&self, name: &str, args: &Value) -> Result<Outcome, String> {
        let text = |key: &str| {
            args[key]
                .as_str()
                .map(str::trim)
                .unwrap_or_default()
                .to_owned()
        };
        Ok(match name {
            "list_operations" if text("query").is_empty() && text("tag").is_empty() => {
                // senza filtri solo le aree: l'elenco intero pesa decine di migliaia di caratteri
                let mut areas = std::collections::BTreeMap::<String, usize>::new();
                for op in operations("", "", &self.grant.levels) {
                    for tag in op["tags"].as_array().into_iter().flatten() {
                        *areas
                            .entry(tag.as_str().unwrap_or_default().to_owned())
                            .or_default() += 1;
                    }
                }
                Outcome::Done {
                    text: json!({ "areas": areas, "note": "Filtra per tag o per testo (query) per avere le operazioni." }).to_string(),
                    error: false,
                    audit: json!({}),
                }
            }
            "list_operations" => {
                let found = operations(&text("query"), &text("tag"), &self.grant.levels);
                Outcome::Done {
                    text: Value::Array(found).to_string(),
                    error: false,
                    audit: json!({}),
                }
            }
            "describe_operation" => {
                let method = text("method").to_lowercase();
                let path = text("path");
                let op = SPEC["paths"][&path][&method].clone();
                if op.is_null()
                    || blocked(&method.to_uppercase().parse().unwrap_or(Method::GET), &path)
                {
                    return Err(format!("operazione sconosciuta: {method} {path}"));
                }
                let mut op = compact_errors(op);
                op = resolve(op, 0);
                if let Some(params) = SPEC["paths"][&path].get("parameters") {
                    op["path_parameters"] = resolve(params.clone(), 0);
                }
                Outcome::Done {
                    text: op.to_string(),
                    error: false,
                    audit: json!({}),
                }
            }
            // `call_operation` resta per i client configurati prima della divisione
            "call_operation" | "read_operation" | "write_operation" => {
                let method: Method = if name == "read_operation" {
                    Method::GET
                } else {
                    text("method")
                        .to_uppercase()
                        .parse()
                        .map_err(|_| "metodo non valido".to_owned())?
                };
                if name == "write_operation" && method == Method::GET {
                    return Err("le letture passano da read_operation".into());
                }
                let path = text("path");
                if !path.starts_with('/')
                    || path.contains(['?', '#'])
                    || path.split('/').any(|s| s == "..")
                {
                    return Err("percorso non valido: inizia con / e senza query".into());
                }
                if blocked(&method, &path) {
                    return Err(format!("{path} non è raggiungibile dall'MCP"));
                }
                if let Some(no) = self.denied(&method, &path) {
                    return Ok(no);
                }
                if let Some(text) = unexpected(&method, &path, &args["query"]) {
                    return Ok(Outcome::Done {
                        text,
                        error: true,
                        audit: json!({ "method": method.as_str(), "path": path, "status": 400 }),
                    });
                }
                let body = args.get("body").filter(|b| !b.is_null()).map(|b| {
                    // un file (es. POST /imports) va com'è: riscritto come JSON arriverebbe tra
                    // virgolette e con gli a capo come `\n`
                    match (b.as_str(), wants_bytes(&method, &path)) {
                        (Some(text), true) => Payload::Bytes(text.as_bytes().to_vec()),
                        _ => Payload::Json(b),
                    }
                });
                let (status, value) = self
                    .call(method.clone(), &path, &query_string(&args["query"]), body)
                    .await;
                done(method.as_str(), &path, status, value)
            }
            "write_operations" => {
                let Some(calls) = args["calls"].as_array().filter(|c| !c.is_empty()) else {
                    return Err("calls: un elenco di scritture".into());
                };
                if calls.len() > MAX_BATCH {
                    return Err(format!("al massimo {MAX_BATCH} scritture per chiamata"));
                }
                let mut results = Vec::with_capacity(calls.len());
                let (mut ok, mut failed) = (0, 0);
                for (index, call) in calls.iter().enumerate() {
                    // ogni riga pesa come una chiamata
                    let spent = crate::guard::hit(&format!("mcp-write|{}", self.tenant), 600)
                        .await
                        .map_err(|e| e.to_string())?;
                    if spent > MAX_WRITES {
                        return Err(format!(
                            "troppe scritture insieme: fatte {index}, riprova fra dieci minuti"
                        ));
                    }
                    let mut row = self.batch_row(call).await.map_err(|e| e.to_string())?;
                    row["index"] = json!(index);
                    if row["ok"] == true {
                        ok += 1;
                    } else {
                        failed += 1;
                    }
                    results.push(row);
                }
                let mut out = done(
                    "POST",
                    "write_operations",
                    200,
                    json!({ "ok": ok, "failed": failed, "results": results }),
                );
                if let Outcome::Done { audit, error, .. } = &mut out {
                    *audit = json!({ "calls": calls.len(), "ok": ok, "failed": failed });
                    *error = ok == 0;
                }
                out
            }
            "import_file" => {
                if let Some(no) = self.denied(&Method::POST, "/imports") {
                    return Ok(no);
                }
                let content = args["content"].as_str().unwrap_or_default();
                let bytes = match text("encoding").as_str() {
                    "" | "text" => content.as_bytes().to_vec(),
                    "base64" => {
                        use base64::Engine as _;
                        base64::engine::general_purpose::STANDARD
                            .decode(content.trim())
                            .map_err(|_| "content non è base64 valido".to_owned())?
                    }
                    _ => return Err("encoding: text o base64".into()),
                };
                let query =
                    query_string(&json!({ "kind": text("kind"), "file_name": text("file_name") }));
                let (status, value) = self
                    .call(
                        Method::POST,
                        "/imports",
                        &query,
                        Some(Payload::Bytes(bytes)),
                    )
                    .await;
                done("POST", "/imports", status, value)
            }
            "search_persons" => {
                self.get("/persons", &query_string(&json!({ "q": text("q") })))
                    .await
            }
            "get_person" => {
                let id: Uuid = text("id").parse().map_err(|_| "id non valido".to_owned())?;
                if let Some(no) = self.denied(&Method::GET, &format!("/persons/{id}")) {
                    return Ok(no);
                }
                let (status, person) = self
                    .call(Method::GET, &format!("/persons/{id}"), "", None)
                    .await;
                if status != 200 {
                    return Ok(done("GET", &format!("/persons/{id}"), status, person));
                }
                // le rate solo se c'è la lettura della contabilità
                let charges_path = format!("/persons/{id}/charges");
                let charges = if self.denied(&Method::GET, &charges_path).is_none() {
                    self.call(Method::GET, &charges_path, "", None).await.1
                } else {
                    Value::Null
                };
                done(
                    "GET",
                    &format!("/persons/{id}"),
                    status,
                    json!({ "person": person, "charges": charges }),
                )
            }
            "overdue_installments" => {
                let days = args["within_days"].as_i64().unwrap_or(0).clamp(0, 365);
                self.get(
                    "/installments/due",
                    &format!("within_days={days}&per_page=200"),
                )
                .await
            }
            "list_bookable_spaces" => self.get("/bookable-spaces", "").await,
            "query_catalog" => {
                let entity = text("entity");
                let mut out = self.get("/queries/catalog", "").await;
                if let Outcome::Done {
                    text, error: false, ..
                } = &mut out
                    && let Ok(Value::Array(sets)) = serde_json::from_str::<Value>(text)
                {
                    // un insieme intero; senza, solo nomi ed etichette
                    let picked: Vec<Value> = if entity.is_empty() {
                        sets.iter()
                            .map(|e| json!({ "name": e["name"], "label": e["label"], "root": e["root"] }))
                            .collect()
                    } else {
                        sets.into_iter()
                            .filter(|e| e["name"] == entity.as_str())
                            .collect()
                    };
                    if !entity.is_empty() && picked.is_empty() {
                        return Err(format!("insieme sconosciuto: {entity}"));
                    }
                    *text = Value::Array(picked).to_string();
                }
                out
            }
            "query_data" => {
                let rows = args["rows"].as_i64().unwrap_or(200).clamp(1, 1000);
                let query = query_string(&json!({ "q": text("q"), "rows": rows }));
                self.get("/queries/preview", &query).await
            }
            _ => return Err(format!("tool sconosciuto: {name}")),
        })
    }
}

fn done(method: &str, path: &str, status: u16, value: Value) -> Outcome {
    let mut text = if (200..300).contains(&status) {
        value.to_string()
    } else {
        format!("HTTP {status}: {value}")
    };
    if text.len() > MAX_TEXT {
        let cut = (0..=MAX_TEXT)
            .rev()
            .find(|i| text.is_char_boundary(*i))
            .unwrap_or(0);
        text.truncate(cut);
        text.push_str("\n[risposta troncata: restringere la richiesta]");
    }
    Outcome::Done {
        text,
        error: !(200..300).contains(&status),
        audit: json!({ "method": method, "path": path, "status": status }),
    }
}

/// `{"a": 1, "b": ["x", "y"]}` → `a=1&b=x&b=y`.
fn query_string(q: &Value) -> String {
    let Some(map) = q.as_object() else {
        return String::new();
    };
    let scalar = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(_) | Value::Bool(_) => Some(v.to_string()),
        _ => None,
    };
    // in ordine di chiave: serde_json qui conserva l'ordine d'inserimento (preserve_order di Laravel)
    map.iter()
        .collect::<std::collections::BTreeMap<_, _>>()
        .into_iter()
        .flat_map(|(k, v)| {
            match v {
                Value::Array(items) => items.iter().filter_map(scalar).collect(),
                _ => scalar(v).into_iter().collect::<Vec<_>>(),
            }
            .into_iter()
            .map(move |v| {
                format!(
                    "{}={}",
                    crate::actions::domains::url_escape(k),
                    crate::actions::domains::url_escape(&v)
                )
            })
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// Il contratto OpenAPI delle rotte dell'ente, come JSON.
static SPEC: LazyLock<Value> = LazyLock::new(|| {
    serde_json::to_value(crate::routes::tenant_openapi()).expect("contratto OpenAPI")
});

/// Operazioni raggiungibili col consenso, filtrate per testo e tag.
fn operations(query: &str, tag: &str, levels: &Levels) -> Vec<Value> {
    let query = query.to_lowercase();
    let mut found = Vec::new();
    for (path, item) in SPEC["paths"].as_object().into_iter().flatten() {
        for (method, op) in item.as_object().into_iter().flatten() {
            let Ok(m) = method.to_uppercase().parse::<Method>() else {
                continue;
            };
            if m.as_str() == "PARAMETERS" || blocked(&m, path) || !allows(levels, &m, path) {
                continue;
            }
            let summary = op["summary"].as_str().unwrap_or_default();
            let tags: Vec<&str> = op["tags"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let haystack = format!(
                "{path} {summary} {} {}",
                op["description"].as_str().unwrap_or_default(),
                tags.join(" ")
            )
            .to_lowercase();
            if (!tag.is_empty() && !tags.contains(&tag))
                || (!query.is_empty() && !haystack.contains(&query))
            {
                continue;
            }
            found.push(
                json!({ "method": m.as_str(), "path": path, "summary": summary, "tags": tags }),
            );
            if found.len() >= 200 {
                return found;
            }
        }
    }
    found
}

/// Le risposte d'errore col solo codice (`404: not_found`): il corpo è sempre `ErrorBody`, descritto
/// una volta nelle istruzioni del server.
fn compact_errors(mut op: Value) -> Value {
    if let Some(responses) = op.get_mut("responses").and_then(Value::as_object_mut) {
        for (status, response) in responses.iter_mut() {
            if !status.starts_with('2') {
                *response = response["description"].clone();
            }
        }
    }
    op
}

/// Sostituisce i `$ref` agli schemi con gli schemi stessi, fino a qualche livello.
fn resolve(value: Value, depth: usize) -> Value {
    match value {
        Value::Object(map) => {
            if let Some(name) = map
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|r| r.strip_prefix("#/components/schemas/"))
            {
                return if depth > 6 {
                    json!({ "schema": name })
                } else {
                    resolve(SPEC["components"]["schemas"][name].clone(), depth + 1)
                };
            }
            Value::Object(
                map.into_iter()
                    .map(|(k, v)| (k, resolve(v, depth)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(|v| resolve(v, depth)).collect()),
        other => other,
    }
}

static TOOLS: LazyLock<Value> = LazyLock::new(|| {
    let read = json!({ "readOnlyHint": true, "openWorldHint": false });
    json!([
        {
            "name": "list_operations",
            "title": "Operazioni del gestionale",
            "description": "Elenca le operazioni dell'API del gestionale (metodo, percorso, riassunto) che l'accesso concesso permette: le GET delle aree in lettura, anche le altre in quelle in scrittura. Filtra per testo libero (query) o per tag.",
            "inputSchema": { "type": "object", "properties": {
                "query": { "type": "string", "description": "Testo da cercare in percorso e descrizione" },
                "tag": { "type": "string", "description": "Area, per esempio persons, money, events" } } },
            "annotations": read,
        },
        {
            "name": "describe_operation",
            "title": "Dettaglio di un'operazione",
            "description": "Parametri, corpo e risposta di un'operazione trovata con list_operations.",
            "inputSchema": { "type": "object", "required": ["method", "path"], "properties": {
                "method": { "type": "string", "description": "GET, POST, PUT, PATCH o DELETE" },
                "path": { "type": "string", "description": "Percorso come in list_operations, con i segnaposto {id}" } } },
            "annotations": read,
        },
        {
            "name": "read_operation",
            "title": "Legge con un'operazione",
            "description": "Esegue un'operazione GET dell'API con i permessi dell'account: vuole la lettura dell'area.",
            "inputSchema": { "type": "object", "required": ["path"], "properties": {
                "path": { "type": "string", "description": "Percorso con i valori al posto dei segnaposto, senza query" },
                "query": { "type": "object", "description": "Parametri della query" } } },
            "annotations": read,
        },
        {
            "name": "write_operation",
            "title": "Scrive con un'operazione",
            "description": "Esegue un'operazione POST, PUT, PATCH o DELETE dell'API con i permessi dell'account: vuole la scrittura dell'area.",
            "inputSchema": { "type": "object", "required": ["method", "path"], "properties": {
                "method": { "type": "string", "enum": ["POST", "PUT", "PATCH", "DELETE"] },
                "path": { "type": "string", "description": "Percorso con i valori al posto dei segnaposto, senza query" },
                "query": { "type": "object", "description": "Parametri della query" },
                "body": { "description": "Corpo JSON della richiesta; per un'operazione che vuole un file (application/octet-stream) il testo del file, che va com'è" } } },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "openWorldHint": false },
        },
        {
            "name": "write_operations",
            "title": "Più scritture in una volta",
            "description": "Esegue fino a 100 scritture come write_operation, una dopo l'altra: se una fallisce le altre vanno avanti, e ognuna ha il suo esito (ok, status, result o error). Con key (unica per account, per esempio \"quota-2026-<socio>\") una scrittura riuscita non si ripete: rilanciando la stessa riga torna la risposta di allora con replayed true. Dopo un errore la chiave è di nuovo libera. Per la stessa modifica su molti record c'è POST /bulk-changes, con anteprima e annullo.",
            "inputSchema": { "type": "object", "required": ["calls"], "properties": {
                "calls": { "type": "array", "maxItems": 100, "items": { "type": "object", "required": ["method", "path"], "properties": {
                    "method": { "type": "string", "enum": ["POST", "PUT", "PATCH", "DELETE"] },
                    "path": { "type": "string" },
                    "query": { "type": "object" },
                    "body": {},
                    "key": { "type": "string", "maxLength": 200, "description": "Chiave contro i doppioni" } } } } } },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "openWorldHint": false },
        },
        {
            "name": "import_file",
            "title": "Carica un file da importare",
            "description": "Carica un CSV o XLSX (prima riga: intestazioni) per un import e restituisce le colonne lette, le prime righe e l'abbinamento proposto. Non importa nulla: poi POST /imports/{import}/runs con dry_run true per il report, e con dry_run false per importare. Un CSV va come testo (encoding text), un XLSX in base64.",
            "inputSchema": { "type": "object", "required": ["kind", "file_name", "content"], "properties": {
                "kind": { "type": "string", "enum": ["members", "installments", "loans"], "description": "Soci e persone, rate o prestiti" },
                "file_name": { "type": "string", "description": "Nome del file, es. soci.csv" },
                "content": { "type": "string", "description": "Il contenuto del file" },
                "encoding": { "type": "string", "enum": ["text", "base64"], "description": "text (CSV, predefinito) o base64 (XLSX)" } } },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false },
        },
        {
            "name": "search_persons",
            "title": "Cerca persone",
            "description": "Cerca persone per nome, cognome, codice fiscale, email o telefono.",
            "inputSchema": { "type": "object", "required": ["q"], "properties": { "q": { "type": "string" } } },
            "annotations": read,
        },
        {
            "name": "get_person",
            "title": "Scheda di una persona",
            "description": "Scheda di una persona con le sue rate.",
            "inputSchema": { "type": "object", "required": ["id"], "properties": { "id": { "type": "string", "format": "uuid" } } },
            "annotations": read,
        },
        {
            "name": "overdue_installments",
            "title": "Rate scadute",
            "description": "Rate da pagare già scadute, dalla più vecchia; con within_days anche quelle che scadono nei prossimi giorni.",
            "inputSchema": { "type": "object", "properties": { "within_days": { "type": "integer", "minimum": 0, "maximum": 365 } } },
            "annotations": read,
        },
        {
            "name": "list_bookable_spaces",
            "title": "Spazi ed eventi",
            "description": "Spazi ed eventi che si prenotano adesso, con tipologia, luogo, tag e tariffe.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": read,
        },
        {
            "name": "query_catalog",
            "title": "Dati interrogabili",
            "description": "Gli insiemi che query_data può usare, secondo i permessi dell'account; con entity i campi (con tipo e codici ammessi) e i collegamenti di quell'insieme. Ogni insieme ha il campo id. Le richieste già scritte degli elenchi del gestionale (persone, soci, iscritti, prima nota, detrazioni, RASD…) sono nel campo q di GET /lists: si usano così o si modificano.",
            "inputSchema": { "type": "object", "properties": {
                "entity": { "type": "string", "description": "Nome dell'insieme, es. memberships; assente = solo l'elenco degli insiemi" } } },
            "annotations": read,
        },
        {
            "name": "query_data",
            "title": "Interroga i dati",
            "description": "Esegue una richiesta OData v4 (sottoinsieme) sui dati dell'ente e restituisce intestazioni, righe e totale. Nomi da query_catalog. Forma: insieme?$select=campo,collegamento/campo&$filter=…&$compute=…&$orderby=campo desc&$top=N. $select=campo as 'Intestazione' cambia il nome della colonna, $search='testo' cerca nelle colonne. Filtri: eq ne gt ge lt le and or not in, contains/startswith/endswith/tolower/toupper/year/month/day, now(), date sub duration'P30D', collegamento/any(x: x/campo eq 'v') e /all(...). Colonne calcolate: collegamento/$count as Nome, collegamento/$filter(cond)/$count as Nome, collegamento/aggregate(campo with sum|min|max|average|countdistinct) as Nome. Testi tra apici singoli, date AAAA-MM-GG senza apici. Esempio: persons?$select=lastName,firstName&$filter=enrollments/any(x: x/status eq 'active')&$compute=installments/$filter(status eq 'overdue')/aggregate(open with sum) as Scaduto",
            "inputSchema": { "type": "object", "required": ["q"], "properties": {
                "q": { "type": "string", "description": "La richiesta OData, es. persons?$filter=age lt 18" },
                "rows": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Righe da restituire (200 se assente); il totale arriva comunque" } } },
            "annotations": read,
        },
    ])
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percorsi_bloccati() {
        assert!(blocked(&Method::GET, "/auth/2fa"));
        assert!(blocked(&Method::POST, "/oauth/grants"));
        assert!(blocked(&Method::PUT, "/me/locale"));
        assert!(!blocked(&Method::GET, "/me"));
        assert!(!blocked(&Method::GET, "/authors"));
        assert!(blocked(&Method::GET, "/safeguarding-reports/1"));
        assert!(!blocked(&Method::GET, "/persons"));
    }

    #[test]
    fn query_dai_parametri() {
        assert_eq!(
            query_string(&json!({ "q": "rossi mario", "n": 2, "t": ["a", "b"] })),
            "n=2&q=rossi%20mario&t=a&t=b"
        );
        assert_eq!(query_string(&Value::Null), "");
    }
}
