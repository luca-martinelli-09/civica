//! Le query di `http::handlers::enrollment_activity`.

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Le voci più recenti che si mostrano.
const LIMIT: i64 = 200;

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

/// Le ultime voci dell'audit di un'iscrizione e delle righe collegate, dalla più recente.
pub async fn list(enrollment: Uuid) -> laravel::Result<Vec<Row>> {
    // SQL: le righe collegate portano `enrollment_id` nella copia dell'audit (anche quelle senza id
    // proprio, come le scelte); shortcut: jsonb letti senza indice, come in `party_activity`
    crate::sql::query(
        "select l.id, l.at,
                (select p.first_name || ' ' || p.last_name from account a
                 join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = l.account_id) as author,
                l.operator_id is not null as by_operator, l.action, l.entity, l.before, l.after
         from audit_log l
         where l.action in ('create', 'update', 'delete', 'restore', 'undo')
           and ((l.entity = 'enrollment' and l.entity_id = $1)
                or (l.entity in ('enrollment_option', 'enrollment_suspension', 'assignment', 'charge')
                    and $1::text in (l.after ->> 'enrollment_id', l.before ->> 'enrollment_id')))
         order by l.id desc
         limit $2",
    )
    .bind(enrollment)
    .bind(LIMIT)
    .all()
    .await
}
