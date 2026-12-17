//! Protezioni comuni a tutte le risposte (revisione di sicurezza F14): intestazioni HTTP di
//! sicurezza e limiti di frequenza per indirizzo IP sui moduli pubblici che chiunque può chiamare
//! senza accesso (attivazione di un ente, prenotazioni, recupero della password e link di accesso,
//! che mandano email). Il login ha già il suo limite sui tentativi falliti.

use crate::State;
use crate::sql::Fetch as _;
use axum::extract::Request;
use axum::http::{HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use laravel::db;

use crate::AppState;
use crate::error::AppError;

/// Percorso, richieste ammesse, finestra in secondi.
const LIMITS: &[(&str, i32, i32)] = &[
    ("/api/platform/signup", 10, 3600),
    ("/api/public/bookings", 30, 600),
    // l'ingresso dei volontari col codice: un passaggio a richiesta, quindi largo; ferma chi prova codici
    ("/api/public/checkin", 600, 600),
    ("/api/public/checkin/bookings", 30, 600),
    ("/api/public/checkin/sync", 60, 600),
    ("/api/public/booking-payments", 30, 600),
    ("/api/public/family-signup", 10, 3600),
    ("/api/public/tax-code", 30, 600),
    ("/api/auth/password-reset", 10, 600),
    ("/api/auth/magic-link", 10, 600),
    // accessi: il limite per email c'è già, questo ferma chi prova tante email dallo stesso indirizzo
    ("/api/auth/login", 30, 600),
    ("/api/auth/2fa/verification", 30, 600),
    ("/api/platform/login", 10, 900),
    ("/api/platform/2fa/confirmation", 10, 900),
    ("/api/platform/2fa/verification", 10, 900),
    // più larga dell'accesso: conta anche chi chiude la finestra del dispositivo e riprova
    ("/api/platform/passkeys/login/challenge", 30, 900),
    ("/api/platform/passkeys/login/finish", 10, 900),
    // l'invito di un operatore: chi prova token a caso
    ("/api/platform/invitation/acceptance", 10, 900),
    ("/api/oauth/register", 20, 3600),
    ("/api/oauth/token", 60, 600),
    // i figli dal portale: oltre al tetto per account, chi crea account in serie
    ("/api/portal/children", 20, 3600),
];

/// Le letture senza accesso con un limite: i comuni suggeriti mentre si scrive.
const READ_LIMITS: &[(&str, i32, i32)] = &[("/api/public/places", 120, 600)];

/// Limite per indirizzo IP sui moduli pubblici; senza indirizzo (test in processo) non si conta.
pub async fn limit(mut req: Request, next: Next) -> Response {
    if let Some((path, max, window)) = limit_for(req.method(), req.uri().path())
        && let Some(ip) = crate::tenancy::client_ip(&mut req)
    {
        match hit(&format!("{path}|{ip}"), *window).await {
            Ok(n) if n > *max => return AppError::RateLimited.into_response(),
            Ok(_) => {}
            // il contatore non deve fermare il servizio
            Err(e) => tracing::error!(error = %e, "limite di frequenza"),
        }
    }
    next.run(req).await
}

/// Il limite di una richiesta, se c'è: i moduli di `LIMITS` e i webhook in entrata.
fn limit_for(method: &Method, path: &str) -> Option<&'static (&'static str, i32, i32)> {
    // il router di Laravel ignora le barre finali: `/api/auth/login/` è lo stesso login
    let path = path.trim_end_matches('/');
    let limits = match *method {
        Method::POST => LIMITS,
        Method::GET => READ_LIMITS,
        _ => &[],
    };
    let exact = limits.iter().find(|(p, _, _)| path == *p);
    // i webhook in entrata: un lettore all'ingresso chiama spesso, ma non migliaia di volte
    exact.or_else(|| {
        path.starts_with("/api/hooks/")
            .then_some(&("/api/hooks", 240, 60))
    })
}

/// Conta una richiesta per la chiave nella finestra di `window` secondi; restituisce quante ne
/// ha contate la finestra in corso.
pub(crate) async fn hit(key: &str, window: i32) -> laravel::Result<i32> {
    // SQL: upsert che azzera la finestra scaduta e restituisce il conteggio, fuori dalla richiesta
    crate::sql::query_outside(
        "insert into platform.rate_limit (key, window_started_at, hits) values ($1, now(), 1)
         on conflict (key) do update set
             hits = case when rate_limit.window_started_at > now() - make_interval(secs => $2)
                         then rate_limit.hits + 1 else 1 end,
             window_started_at = case when rate_limit.window_started_at > now() - make_interval(secs => $2)
                                      then rate_limit.window_started_at else now() end
         returning hits",
    )
    .bind(key)
    .bind(f64::from(window)).scalar_one()
    .await
}

/// Toglie i contatori più vecchi di un giorno e gli accessi falliti più vecchi di 30 giorni. La
/// chiama il worker.
pub async fn sweep() -> laravel::Result<u64> {
    let counters = db::table("platform.rate_limit")
        .filter(db::raw!("window_started_at < now() - interval '1 day'"))
        .delete()
        .await?;
    let failures = db::table("platform.login_failure")
        .filter(db::raw!("at < now() - interval '30 days'"))
        .delete()
        .await?;
    Ok(counters + failures)
}

/// Intestazioni di sicurezza su ogni risposta dell'API: niente sniffing del tipo, incorniciamento
/// solo dallo stesso sito, niente cache dei dati, referrer ridotto e HSTS quando si serve in HTTPS.
pub async fn headers(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    h.entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    if state.secure_cookies {
        h.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_barra_finale_non_salta_il_limite() {
        for path in ["/api/auth/login", "/api/auth/login/", "/api/auth/login//"] {
            assert_eq!(
                limit_for(&Method::POST, path).map(|l| l.0),
                Some("/api/auth/login"),
                "{path}"
            );
        }
        assert!(limit_for(&Method::GET, "/api/auth/login/").is_none());
        assert_eq!(
            limit_for(&Method::POST, "/api/hooks/abc/").map(|l| l.0),
            Some("/api/hooks")
        );
    }

    #[test]
    fn ogni_limite_e_di_una_rotta_che_c_e() {
        let api: serde_json::Value =
            serde_json::from_str(include_str!("../web/src/lib/api/openapi.json")).unwrap();
        // le rotte OAuth della RFC non sono nel contratto
        for (path, _, _) in LIMITS.iter().filter(|l| !l.0.starts_with("/api/oauth/")) {
            let route = path.strip_prefix("/api").unwrap();
            assert!(api["paths"][route]["post"].is_object(), "{path}");
        }
        for (path, _, _) in READ_LIMITS {
            let route = path.strip_prefix("/api").unwrap();
            assert!(api["paths"][route]["get"].is_object(), "{path}");
        }
    }
}
