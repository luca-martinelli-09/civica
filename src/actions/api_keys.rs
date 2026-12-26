//! API pubblica (analisi §19): un'integrazione esterna legge i dati dell'ente con una chiave
//! (`Authorization: Bearer gak_…`) che ha i suoi permessi. Risposte in una busta comune
//! (`data`, `next_cursor`) e paginazione a cursore; la documentazione è quella di `/api/docs`.

//!
//! Qui il controllo della chiave, coi permessi e il limite di frequenza; gli handler sono in
//! `api_enrollments`, `api_offers` e `api_keys`.
//!
//! Con la stessa chiave si chiama anche l'API interna delle pagine (`through`): la richiesta gira
//! come l'account che ha creato la chiave, coi livelli per area della chiave
//! (`actions::oauth::AREAS`) sopra i permessi dei suoi ruoli, come un tool MCP (`mcp::CALL`).

use std::net::IpAddr;

use axum::extract::Request;
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse as _, Response};
use laravel::db::{self, values};
use serde_json::json;
use uuid::Uuid;

use crate::actions::oauth::{Level, LevelMap, Levels, area, levels};
use crate::auth::token_hash;
use crate::error::AppError;
use crate::sql::{Fetch as _, Jsonb};

/// I livelli di una chiave: quelli salvati; una chiave di prima, con i soli `scopes` di `/v1`,
/// ha Lettura in Iscrizioni e attività.
pub fn key_levels(map: &LevelMap, scopes: &[String]) -> Levels {
    let mut levels = levels(map);
    if map.is_empty() && !scopes.is_empty() {
        levels[area("/enrollments")] = Level::Read;
    }
    levels
}

/// Il token di `Authorization: Bearer …`.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::trim)
}

/// Richieste al minuto per chiave.
pub const RATE_PER_MINUTE: i32 = 120;

/// Un indirizzo IP o una rete CIDR, come li legge il tipo `inet` del database.
pub fn valid_ip(value: &str) -> bool {
    let (ip, bits) = match value.split_once('/') {
        Some((ip, bits)) => (ip, Some(bits)),
        None => (value, None),
    };
    ip.parse::<IpAddr>().is_ok_and(|ip| {
        let most = if ip.is_ipv4() { 32 } else { 128 };
        bits.is_none_or(|b| b.parse::<u8>().is_ok_and(|b| b <= most))
    })
}

/// Controlla la chiave della richiesta (non revocata, non scaduta, dall'indirizzo ammesso, con il
/// permesso richiesto e nel limite di frequenza) e ne segna l'uso.
pub async fn authorize(
    headers: &HeaderMap,
    scope: &'static str,
) -> Result<Option<Vec<Uuid>>, AppError> {
    use crate::permissions::{self, API_KEY_MANAGE, OFFER_READ, PERSON_READ};
    type PublicKey = (
        Jsonb<Vec<String>>,
        Jsonb<LevelMap>,
        bool,
        Option<Uuid>,
        Option<Uuid>,
    );
    let token = bearer(headers).ok_or(AppError::Unauthenticated)?;
    let hash = token_hash(token);
    // SQL: `scopes` e `levels` (jsonb) e il confronto dell'indirizzo con le reti ammesse (`inet`)
    let key: Option<PublicKey> = crate::sql::query(
        "select scopes, levels,
                jsonb_array_length(allowed_ips) = 0
                or exists (select 1 from jsonb_array_elements_text(allowed_ips) a
                           where $2::inet <<= a::inet), k.created_by_account_id, creator.person_id
         from api_key k left join account creator on creator.tenant_id = k.tenant_id
           and creator.id = k.created_by_account_id and creator.status = 'active'
         where k.token_hash = $1 and k.revoked_at is null and (k.expires_at is null or k.expires_at > now())",
    )
    .bind(&hash)
    .bind(crate::tenancy::request_ip().map(|ip| ip.to_string()))
    .optional()
    .await?;
    let Some((scopes, map, from_allowed_ip, account, person)) = key else {
        return Err(AppError::Unauthenticated);
    };
    if !from_allowed_ip {
        return Err(AppError::Forbidden("api_key.ip"));
    }
    // una chiave di prima vale coi suoi `scopes`, come sempre; una nuova con la lettura in
    // Iscrizioni e attività (le due rotte di `/v1` sono di quell'area)
    let allowed = if scopes.0.is_empty() {
        levels(&map.0)[area("/enrollments")] >= Level::Read
    } else {
        scopes.0.iter().any(|s| s == scope)
    };
    if !allowed {
        return Err(AppError::Forbidden(scope));
    }
    let mut offers = None;
    if let Some(account) = account {
        let person = person.ok_or(AppError::Unauthenticated)?;
        if !permissions::has(account, API_KEY_MANAGE).await? {
            return Err(AppError::Unauthenticated);
        }
        // SQL: come per l'accesso, dove l'ente chiede la verifica in due passaggi a chi ha un ruolo
        let missing: bool = crate::sql::query(
            "select t.require_staff_2fa and a.totp_enabled_at is null
             from account a join platform.tenant t on t.id = a.tenant_id where a.id = $1",
        )
        .bind(account)
        .scalar_one()
        .await?;
        if missing {
            return Err(AppError::TwoFactorSetupRequired);
        }
        crate::tenancy::act_as(account, None).await?;
        let required = if scope == "offers.read" {
            &[PERSON_READ, OFFER_READ][..]
        } else {
            &[PERSON_READ][..]
        };
        if permissions::held(account, required).await?.is_empty() {
            return Err(AppError::Forbidden(scope));
        }
        if scope == "offers.read" && !permissions::beyond_own(account, required).await? {
            offers = Some(crate::actions::data::teaching::offers(person).await?);
        }
    } else if scopes.0.is_empty() || !map.0.is_empty() {
        // Solo le integrazioni storiche con scopes espliciti possono essere senza titolare.
        return Err(AppError::Unauthenticated);
    }
    // la finestra si conta solo per le richieste accettate; l'ultimo uso al più una volta al minuto
    // SQL: `update … returning` della finestra di un minuto
    let count: i32 = crate::sql::query(
        "update api_key set
                last_used_at = case when last_used_at > now() - interval '1 minute' then last_used_at else now() end,
                window_count = case when window_started_at > now() - interval '1 minute' then window_count + 1 else 1 end,
                window_started_at = case when window_started_at > now() - interval '1 minute' then window_started_at else now() end
         where token_hash = $1 returning window_count",
    )
    .bind(&hash)
    .scalar_one()
    .await?;
    if count > RATE_PER_MINUTE {
        return Err(AppError::RateLimited);
    }
    Ok(offers)
}

/// id, nome, account che l'ha creata, livelli, `scopes`, dall'indirizzo ammesso.
type KeyRow = (
    Uuid,
    String,
    Uuid,
    Jsonb<LevelMap>,
    Jsonb<Vec<String>>,
    bool,
);

/// La chiave che apre l'API interna, con l'account che l'ha creata.
struct Key {
    id: Uuid,
    name: String,
    account_id: Uuid,
    levels: Levels,
}

/// Middleware, dentro la transazione dell'ente (`tenancy::resolve_tenant`): una richiesta con
/// `Authorization: Bearer gak_…` fuori da `/v1` gira come l'account che ha creato la chiave, coi
/// livelli della chiave, e lascia una riga `api_key` nel registro. Senza chiave passa com'è.
pub async fn through(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let path = path.strip_prefix("/api").unwrap_or(path).to_owned();
    let under = |p: &str| path == p || path.starts_with(&format!("{p}/"));
    let Some(token) = bearer(req.headers())
        .filter(|t| t.starts_with("gak_") && !under("/v1"))
        .map(str::to_owned)
    else {
        return next.run(req).await;
    };
    let key = match open(req.headers().clone(), req.method().clone(), &token, &path).await {
        Ok(key) => key,
        Err(e) => return e.into_response(),
    };
    let tenant = req
        .extensions()
        .get::<crate::tenancy::Tenant>()
        .map(|t| t.id);
    let method = req.method().to_string();
    let call = crate::mcp::Call {
        account_id: key.account_id,
        levels: key.levels,
    };
    // il livello dell'area prima dell'handler, che potrebbe rifiutare il corpo prima dell'account
    let res = if crate::actions::oauth::allows(&key.levels, req.method(), &path) {
        crate::mcp::as_call(call, next.run(req)).await
    } else {
        AppError::Forbidden("api_key.scope").into_response()
    };
    let detail = json!({ "name": key.name, "method": method, "path": path, "status": res.status().as_u16() });
    // resta anche se la risposta è un errore: fuori dalla transazione della richiesta
    if let Some(tenant) = tenant
        && let Err(e) = crate::tenancy::run(tenant, async || {
            db::table("audit_log")
                .insert(values! {
                    account_id: key.account_id,
                    ip: db::raw!("nullif(current_setting('app.ip', true), '')"),
                    action: "api_key",
                    entity: "api_key",
                    entity_id: key.id,
                    after: detail,
                })
                .await
        })
        .await
    {
        return AppError::from(e).into_response();
    }
    res
}

/// Controlla la chiave per l'API interna: niente cookie della sessione insieme alla chiave (400),
/// percorso non bloccato, chiave valida dall'indirizzo ammesso, account che l'ha creata attivo e
/// ancora con `api_key.manage` (altrimenti 401), limite di frequenza.
async fn open(
    headers: HeaderMap,
    method: axum::http::Method,
    token: &str,
    path: &str,
) -> Result<Key, AppError> {
    let jar = axum_extra::extract::CookieJar::from_headers(&headers);
    if jar.get(crate::auth::SESSION_COOKIE).is_some() {
        return Err(AppError::ApiKeyInvalid("chiave e sessione insieme".into()));
    }
    // i percorsi chiusi agli assistenti MCP, e la gestione delle chiavi: una chiave non ne crea altre
    if crate::mcp::blocked(&method, path) || path == "/api-keys" || path.starts_with("/api-keys/") {
        return Err(AppError::Forbidden("api_key.path"));
    }
    let hash = token_hash(token);
    // SQL: i jsonb della chiave, l'account attivo che l'ha creata e le reti ammesse (`inet`)
    let key: Option<KeyRow> = crate::sql::query(
        "select k.id, k.name, a.id, k.levels, k.scopes,
                    jsonb_array_length(k.allowed_ips) = 0
                    or exists (select 1 from jsonb_array_elements_text(k.allowed_ips) i
                               where $2::inet <<= i::inet)
             from api_key k
             join account a on a.tenant_id = k.tenant_id and a.id = k.created_by_account_id
                           and a.status = 'active'
             where k.token_hash = $1 and k.revoked_at is null
               and (k.expires_at is null or k.expires_at > now())",
    )
    .bind(&hash)
    .bind(crate::tenancy::request_ip().map(|ip| ip.to_string()))
    .optional()
    .await?;
    let Some((id, name, account_id, map, scopes, from_allowed_ip)) = key else {
        return Err(AppError::Unauthenticated);
    };
    if !from_allowed_ip {
        return Err(AppError::Forbidden("api_key.ip"));
    }
    // chi l'ha creata non gestisce più le chiavi: la chiave non vale più
    if !crate::permissions::has(account_id, crate::permissions::API_KEY_MANAGE).await? {
        return Err(AppError::Unauthenticated);
    }
    // fuori dalla transazione, come per MCP: conta anche le richieste rifiutate
    match crate::guard::hit(&format!("api_key|{id}"), 60).await {
        Ok(n) if n > RATE_PER_MINUTE => return Err(AppError::RateLimited),
        Ok(_) => {}
        Err(e) => tracing::error!(error = %e, "limite di frequenza della chiave"),
    }
    db::table("api_key")
        .filter(
            db::col("id").eq(id)
                & db::raw!("(last_used_at is null or last_used_at <= now() - interval '1 minute')"),
        )
        .update(values! { last_used_at: db::raw!("now()") })
        .await?;
    Ok(Key {
        id,
        name,
        account_id,
        levels: key_levels(&map.0, &scopes.0),
    })
}

#[cfg(test)]
mod tests {
    use super::{key_levels, valid_ip};
    use crate::actions::oauth::{Level, LevelMap, area};

    #[test]
    fn livelli_delle_chiavi_di_prima() {
        let old = key_levels(&LevelMap::new(), &["offers.read".to_owned()]);
        assert_eq!(old[area("/offers")], Level::Read);
        assert_eq!(old[area("/persons")], Level::None);
        let new = key_levels(&LevelMap::new(), &[]);
        assert!(new.iter().all(|l| *l == Level::None));
    }

    #[test]
    fn indirizzi_ammessi() {
        for ok in ["203.0.113.7", "203.0.113.0/24", "2001:db8::/32", "::1"] {
            assert!(valid_ip(ok), "{ok}");
        }
        for bad in [
            "",
            "x",
            "203.0.113.0/33",
            "2001:db8::/129",
            "1.2.3.4/",
            "1.2.3",
        ] {
            assert!(!valid_ip(bad), "{bad}");
        }
    }
}
