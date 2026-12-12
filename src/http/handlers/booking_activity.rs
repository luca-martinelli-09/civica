//! Registro delle modifiche di una prenotazione: la prenotazione stessa, i suoi partecipanti e
//! gli addebiti con le loro rettifiche (sconti, cambi d'importo, gratis, col motivo), dalla più
//! recente, campo per campo come nella scheda della persona.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::party_activity::{
    ActivityCategory, ActivityEntry, changes, custom_labels, name_references,
};
use crate::models::BookingPolicy;
use crate::sql::Fetch as _;

/// Le voci più recenti che si mostrano.
const LIMIT: i64 = 200;

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    at: DateTime<Utc>,
    author: Option<String>,
    by_operator: bool,
    action: String,
    entity: String,
    before: Option<sqlx::types::Json<Map<String, Value>>>,
    after: Option<sqlx::types::Json<Map<String, Value>>>,
}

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
    // SQL: le righe collegate portano `booking_id` nella copia dell'audit; gli addebiti sono quelli
    // della prenotazione (`charge_id`, anche passati); shortcut: jsonb letti senza indice, come in
    // `party_activity`
    let rows: Vec<Row> = crate::sql::query(
        "select l.id, l.at,
                (select p.first_name || ' ' || p.last_name from account a
                 join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = l.account_id) as author,
                l.operator_id is not null as by_operator, l.action, l.entity, l.before, l.after
         from audit_log l
         where l.action in ('create', 'update', 'delete', 'restore', 'undo')
           and ((l.entity = 'booking' and l.entity_id = $1)
                or (l.entity = 'booking_participant' and $1::text in (l.after ->> 'booking_id', l.before ->> 'booking_id'))
                or (l.entity = 'charge' and l.entity_id::text in (
                      select coalesce(x.after ->> 'charge_id', x.before ->> 'charge_id') from audit_log x
                      where x.entity = 'booking' and x.entity_id = $1))
                or (l.entity = 'charge_adjustment' and coalesce(l.after ->> 'charge_id', l.before ->> 'charge_id') in (
                      select coalesce(x.after ->> 'charge_id', x.before ->> 'charge_id') from audit_log x
                      where x.entity = 'booking' and x.entity_id = $1)))
         order by l.id desc
         limit $2",
    )
    .bind(booking)
    .bind(LIMIT)
    .all()
    .await?;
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
