//! API pubblica (analisi §19): un'integrazione esterna legge i dati dell'ente con una chiave
//! (`Authorization: Bearer gak_…`) che ha i suoi permessi. Risposte in una busta comune
//! (`data`, `next_cursor`) e paginazione a cursore; la documentazione è quella di `/api/docs`.

//!
//! Qui il controllo della chiave, coi permessi e il limite di frequenza; gli handler sono in
//! `api_enrollments`, `api_offers` e `api_keys`.

use axum::http::{HeaderMap, header};

use crate::auth::token_hash;
use crate::error::AppError;
use crate::sql::Fetch as _;

/// I permessi che una chiave può avere.
pub const SCOPES: &[&str] = &["enrollments.read", "offers.read"];

/// Richieste al minuto per chiave.
pub const RATE_PER_MINUTE: i32 = 120;

/// Apre la transazione dell'ente per una chiave valida con il permesso richiesto.
pub async fn authorize(headers: &HeaderMap, scope: &str) -> Result<(), AppError> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthenticated)?;
    // la finestra si conta solo per le richieste accettate: oltre il limite la transazione si annulla
    // SQL: `update … returning` della finestra di un minuto, con gli `scopes` (jsonb)
    let row: Option<(crate::sql::Jsonb<Vec<String>>, i32)> = crate::sql::query(
        "update api_key set last_used_at = now(),
                window_count = case when window_started_at > now() - interval '1 minute' then window_count + 1 else 1 end,
                window_started_at = case when window_started_at > now() - interval '1 minute' then window_started_at else now() end
         where token_hash = $1 and revoked_at is null returning scopes, window_count",
    )
    .bind(token_hash(token.trim())).optional()
    .await?;
    let scopes = match row {
        Some((_, count)) if count > RATE_PER_MINUTE => return Err(AppError::RateLimited),
        other => other.map(|(s, _)| s.0),
    };
    match scopes {
        None => Err(AppError::Unauthenticated),
        Some(s) if !s.iter().any(|x| x == scope) => {
            Err(AppError::Forbidden(if scope == "offers.read" {
                "offers.read"
            } else {
                "enrollments.read"
            }))
        }
        Some(_) => Ok(()),
    }
}
