//! API pubblica (analisi §19): un'integrazione esterna legge i dati dell'ente con una chiave
//! (`Authorization: Bearer gak_…`) che ha i suoi permessi. Risposte in una busta comune
//! (`data`, `next_cursor`) e paginazione a cursore; la documentazione è quella di `/api/docs`.

//!
//! Qui il controllo della chiave, coi permessi e il limite di frequenza; gli handler sono in
//! `api_enrollments`, `api_offers` e `api_keys`.

use std::net::IpAddr;

use axum::http::{HeaderMap, header};

use crate::auth::token_hash;
use crate::error::AppError;
use crate::sql::Fetch as _;

/// I permessi che una chiave può avere.
pub const SCOPES: &[&str] = &["enrollments.read", "offers.read"];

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
pub async fn authorize(headers: &HeaderMap, scope: &'static str) -> Result<(), AppError> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthenticated)?;
    let hash = token_hash(token.trim());
    // SQL: gli `scopes` (jsonb) e il confronto dell'indirizzo con le reti ammesse (`inet`)
    let key: Option<(crate::sql::Jsonb<Vec<String>>, bool)> = crate::sql::query(
        "select scopes,
                jsonb_array_length(allowed_ips) = 0
                or exists (select 1 from jsonb_array_elements_text(allowed_ips) a
                           where $2::inet <<= a::inet)
         from api_key
         where token_hash = $1 and revoked_at is null and (expires_at is null or expires_at > now())",
    )
    .bind(&hash)
    .bind(crate::tenancy::request_ip().map(|ip| ip.to_string()))
    .optional()
    .await?;
    let Some((scopes, from_allowed_ip)) = key else {
        return Err(AppError::Unauthenticated);
    };
    if !from_allowed_ip {
        return Err(AppError::Forbidden("api_key.ip"));
    }
    if !scopes.0.iter().any(|s| s == scope) {
        return Err(AppError::Forbidden(scope));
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::valid_ip;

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
