//! Registro delle modifiche di una prenotazione: la prenotazione stessa, i suoi partecipanti, gli
//! ingressi col titolo e gli addebiti (anche delle quote) con le loro rettifiche (sconti, cambi
//! d'importo, gratis, col motivo), dalla più recente, campo per campo come nella scheda della persona.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::party_activity::{
    ActivityCategory, ActivityEntry, changes, custom_labels, name_references,
};
use crate::models::BookingPolicy;

/// Le voci più recenti che si mostrano.
const LIMIT: i64 = 200;

/// Registro delle modifiche di una prenotazione, le ultime 200 voci. Permesso `payment.record`.
#[utoipa::path(get, path = "/bookings/{booking}/activity", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<ActivityEntry>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<Json<Vec<ActivityEntry>>> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let rows = crate::actions::data::booking_activity::entries(booking, LIMIT).await?;
    let labels = custom_labels(&current.tenant.default_locale).await?;
    let mut items: Vec<ActivityEntry> = rows
        .into_iter()
        .map(|r| ActivityEntry {
            category: if r.entity.starts_with("charge") {
                ActivityCategory::Payments
            } else {
                ActivityCategory::Activities
            },
            changes: changes(r.before.map(|j| j.0), r.after.map(|j| j.0), &labels),
            id: r.id,
            at: r.at,
            author: r.author,
            by_operator: r.by_operator,
            action: r.action,
            entity: r.entity,
        })
        .collect();
    name_references(&mut items, &current.tenant.default_locale).await?;
    Ok(Json(items))
}
