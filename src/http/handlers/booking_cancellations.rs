//! L'annullamento di una prenotazione: chi l'ha fatta entro le ore della regola, la segreteria sempre.

use crate::http::Valid;
use chrono::Duration;
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::bookings::{invalid, rules_of};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::bookings::{CancelInput, may_book};
use crate::permissions::{PAYMENT_RECORD, has};
use crate::support::time::to_utc;

/// Annulla una prenotazione: chi l'ha fatta fino alle ore della regola prima dell'inizio, la
/// segreteria sempre.
#[utoipa::path(post, path = "/bookings/{booking}/cancellation", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = CancelInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(c): Valid<CancelInput>,
) -> laravel::Result<NoContent> {
    let b = crate::booking_flow::locked(booking).await?;
    let (space, person, starts_at) = (b.space_id, b.person_id, to_utc(b.starts_at));
    may_book(&current, person).await?;
    if !has(current.id, PAYMENT_RECORD).await? {
        let rules = rules_of(space).await?;
        if starts_at - Duration::hours(rules.cancel_hours) < crate::support::time::now_utc() {
            return Err(invalid(format!(
                "si annulla fino a {} ore prima",
                rules.cancel_hours
            ))
            .into());
        }
    }
    let reason = Some(c.reason.trim())
        .filter(|r| !r.is_empty())
        .unwrap_or("Annullata");
    crate::booking_flow::close(booking, reason, "cancelled").await?;
    Ok(NoContent)
}
