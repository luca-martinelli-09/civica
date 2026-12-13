//! Le query di `http::handlers::public_booking_payments`.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// La prenotazione trattenuta e non scaduta col codice, bloccata: la prima rata da pagare, chi
/// paga e la scadenza della trattenuta.
pub async fn lock_held(code: &str) -> laravel::Result<Option<(Uuid, Uuid, DateTime<Utc>)>> {
    // SQL: join con addebito e rata, `for update of b` e la scadenza sull'ora del database
    crate::sql::query(
        "select i.id, c.person_id, b.hold_expires_at at time zone 'UTC' from booking b
         join charge c on c.tenant_id = b.tenant_id and c.id = b.charge_id
         join installment i on i.tenant_id = c.tenant_id and i.charge_id = c.id and i.cancelled_at is null
         where b.code = $1 and b.status = 'held' and b.hold_expires_at > now()
         order by i.seq limit 1 for update of b",
    )
    .bind(code)
    .optional()
    .await
}
