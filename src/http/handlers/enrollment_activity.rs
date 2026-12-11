//! Registro delle modifiche di un'iscrizione: l'iscrizione stessa, le sue scelte, sospensioni,
//! assegnazioni e addebiti, dalla più recente, campo per campo come nella scheda della persona.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde_json::{Map, Value};

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::party_activity::{
    ActivityCategory, ActivityEntry, changes, custom_labels, name_references,
};
use crate::models::EnrollmentPolicy;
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

/// Registro delle modifiche di un'iscrizione, le ultime 200 voci. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}/activity", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<ActivityEntry>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    enrollment: crate::models::Enrollment,
) -> laravel::Result<Json<Vec<ActivityEntry>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    // SQL: le righe collegate portano `enrollment_id` nella copia dell'audit (anche quelle senza id
    // proprio, come le scelte); shortcut: jsonb letti senza indice, come in `party_activity`
    let rows: Vec<Row> = crate::sql::query(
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
    .bind(enrollment.id)
    .bind(LIMIT)
    .all()
    .await?;
    let labels = custom_labels(&current.tenant.default_locale).await?;
    let mut items: Vec<ActivityEntry> = rows
        .into_iter()
        .map(|r| ActivityEntry {
            category: if r.entity == "charge" {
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
