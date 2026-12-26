//! Le query di `http::handlers::booking_activity`.

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Una voce del registro.
#[derive(sqlx::FromRow)]
pub struct Row {
    pub id: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub at: DateTime<Utc>,
    pub author: Option<String>,
    pub by_operator: bool,
    pub action: String,
    pub entity: String,
    pub before: Option<sqlx::types::Json<Map<String, Value>>>,
    pub after: Option<sqlx::types::Json<Map<String, Value>>>,
}

/// Le ultime `limit` voci del registro della prenotazione, dei suoi partecipanti, dei suoi ingressi
/// col titolo e dei suoi addebiti.
pub async fn entries(booking: Uuid, limit: i64) -> laravel::Result<Vec<Row>> {
    // SQL: le righe collegate portano `booking_id` nella copia dell'audit; gli addebiti sono quelli
    // della prenotazione e delle quote dei partecipanti (`charge_id`, `share_charge_id`, anche
    // passati); shortcut: jsonb letti senza indice, come in `party_activity`
    // e solo quelli che chi guarda può leggere
    crate::sql::query(
        "with charges as (
           select v.id from (
           select coalesce(x.after ->> 'charge_id', x.before ->> 'charge_id') as id from audit_log x
           where x.entity = 'booking' and x.entity_id = $1
           union
           select coalesce(x.after ->> 'share_charge_id', x.before ->> 'share_charge_id') from audit_log x
           where x.entity = 'booking_participant' and $1::text in (x.after ->> 'booking_id', x.before ->> 'booking_id')) v
           where exists (select 1 from charge c where c.id::text = v.id))
         select l.id, l.at,
                (select p.first_name || ' ' || p.last_name from account a
                 join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = l.account_id) as author,
                l.operator_id is not null as by_operator, l.action, l.entity, l.before, l.after
         from audit_log l
         where l.action in ('create', 'update', 'delete', 'restore', 'undo')
           and ((l.entity = 'booking' and l.entity_id = $1)
                or (l.entity in ('booking_participant', 'pass_use')
                    and $1::text in (l.after ->> 'booking_id', l.before ->> 'booking_id'))
                or (l.entity = 'charge' and l.entity_id::text in (select id from charges))
                or (l.entity = 'charge_adjustment'
                    and coalesce(l.after ->> 'charge_id', l.before ->> 'charge_id') in (select id from charges)))
         order by l.id desc
         limit $2",
    )
    .bind(booking)
    .bind(limit)
    .all()
    .await
}
