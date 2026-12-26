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
    ("/api/auth/password-reset/confirmation", 20, 600),
    ("/api/auth/invitation/acceptance", 20, 600),
    ("/api/auth/magic-link", 10, 600),
    // accessi: il limite per email c'è già, questo ferma chi prova tante email dallo stesso indirizzo
    ("/api/auth/login", 30, 600),
    ("/api/auth/2fa/verification", 30, 600),
    ("/api/auth/passkeys/login/challenge", 60, 900),
    ("/api/auth/passkeys/login/finish", 30, 900),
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
    // ogni segnalazione scrive un'email ai responsabili
    ("/api/portal/safeguarding-reports", 10, 3600),
];

/// Le letture senza accesso con un limite: i comuni suggeriti mentre si scrive.
const READ_LIMITS: &[(&str, i32, i32)] = &[("/api/public/places", 120, 600)];
/// Le disponibilità degli spazi (`/api/public/spaces/…`), che costano: larghe per chi sfoglia il calendario.
const SPACES_LIMIT: &(&str, i32, i32) = &("/api/public/spaces", 300, 600);

/// Limite per indirizzo IP sui moduli pubblici; senza indirizzo (test in processo) non si conta.
pub async fn limit(mut req: Request, next: Next) -> Response {
    if let Some((path, max, window)) = limit_for(req.method(), req.uri().path())
        && let Some(ip) = crate::tenancy::client_ip(&mut req)
    {
        match hit(&format!("{path}|{}", network(ip)), *window).await {
            Ok(n) if n > *max => return AppError::RateLimited.into_response(),
            Ok(_) => {}
            // il contatore non deve fermare il servizio
            Err(e) => tracing::error!(error = %e, "limite di frequenza"),
        }
    }
    next.run(req).await
}

/// L'indirizzo che conta per i limiti: di un IPv6 la rete /64, che è di un cliente solo.
fn network(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v6) if v6.to_ipv4_mapped().is_none() => {
            std::net::Ipv6Addr::from_bits(v6.to_bits() & (u128::MAX << 64)).into()
        }
        other => other,
    }
}

/// Rifiuta una scrittura che il browser dice partita da un'altra pagina: `SameSite` non ferma i
/// sottodomini vicini (gli altri enti), e una rotta senza corpo non ha il controllo del
/// `Content-Type` JSON. Chi non è un browser non manda `Sec-Fetch-Site`.
pub async fn same_origin(req: Request, next: Next) -> Response {
    if from_another_page(&req) {
        return AppError::Forbidden("origin").into_response();
    }
    next.run(req).await
}

fn from_another_page(req: &Request) -> bool {
    let site = req.headers().get("sec-fetch-site");
    !req.method().is_safe()
        && req.headers().contains_key(header::COOKIE)
        && site.is_some_and(|s| s == "same-site" || s == "cross-site")
}

/// Il limite di una richiesta, se c'è: i moduli di `LIMITS` e i webhook in entrata.
fn limit_for(method: &Method, path: &str) -> Option<&'static (&'static str, i32, i32)> {
    // il router di Laravel ignora le barre finali: `/api/auth/login/` è lo stesso login
    let path = path.trim_end_matches('/');
    let limits = match *method {
        Method::POST => LIMITS,
        // un `HEAD` esegue lo stesso lavoro
        Method::GET | Method::HEAD => READ_LIMITS,
        _ => &[],
    };
    let exact = limits.iter().find(|(p, _, _)| path == *p);
    // i webhook in entrata: un lettore all'ingresso chiama spesso, ma non migliaia di volte
    exact.or_else(|| {
        if path.starts_with("/api/hooks/") {
            return Some(&("/api/hooks", 240, 60));
        }
        if !method.is_safe() {
            // cambi e disdette dal link della prenotazione
            return path.starts_with("/api/public/bookings/").then_some(&(
                "/api/public/bookings",
                30,
                600,
            ));
        }
        [
            SPACES_LIMIT,
            &("/api/public/bookings", 120, 600),
            // il rimando a un fornitore esterno scrive uno stato a ogni richiesta
            &("/api/auth/sso", 60, 600),
        ]
        .into_iter()
        .find(|(p, _, _)| path.starts_with(&format!("{p}/")))
    })
}

/// Un posto per una richiesta che aspetta un server scelto dall'ente tenendo aperta la transazione:
/// poche alla volta in tutto il processo, o finirebbero le connessioni al database di tutti gli enti.
pub(crate) fn slow_turn() -> Result<tokio::sync::SemaphorePermit<'static>, crate::error::AppError> {
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    TURNS
        .try_acquire()
        .map_err(|_| crate::error::AppError::RateLimited)
}

/// Al più `most` richieste con questa chiave in `window` secondi, poi `request.rate_limited`.
pub(crate) async fn at_most(
    key: &str,
    window: i32,
    most: i32,
) -> Result<(), crate::error::AppError> {
    if hit(key, window).await? > most {
        return Err(crate::error::AppError::RateLimited);
    }
    Ok(())
}

/// Il turno di una chiamata MCP: ognuna usa più connessioni (la sua e quella della rotta che
/// chiama), quindi aspetta qui, prima di prenderne una.
pub(crate) async fn mcp_turn() -> tokio::sync::SemaphorePermit<'static> {
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(5);
    TURNS.acquire().await.expect("semaforo sempre aperto")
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
    // le sessioni di chi non è mai entrato: servono pochi minuti, fra una richiesta e l'accesso
    let empty = db::table("sessions")
        .filter(db::raw!(
            "user_id is null and last_activity < (now() at time zone 'utc') - interval '1 day'"
        ))
        .delete()
        .await?;
    Ok(counters + failures + empty)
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
    fn scritture_da_altre_pagine_rifiutate() {
        let from = |method: Method, site: &str| {
            let req = axum::http::Request::builder()
                .method(method)
                .header("cookie", "psid=x")
                .header("sec-fetch-site", site)
                .body(axum::body::Body::empty())
                .unwrap();
            from_another_page(&req)
        };
        assert!(from(Method::POST, "same-site"));
        assert!(from(Method::DELETE, "cross-site"));
        assert!(!from(Method::POST, "same-origin"));
        assert!(!from(Method::GET, "cross-site"));
    }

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
