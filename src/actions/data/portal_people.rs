//! Le query di `http::handlers::portal_people`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalEnrollment {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub choices: Vec<String>,
}

/// Le iscrizioni della persona con le scelte, dalle più recenti.
pub async fn enrollments(person: Uuid, locale: &str) -> laravel::Result<Vec<PortalEnrollment>> {
    // SQL: le scelte in un `array_agg` ordinato, date chrono del contratto
    crate::sql::query(
        "select e.id, e.offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name, e.status, e.created_at,
                coalesce((select array_agg(coalesce(c.label_i18n ->> $2, c.label_i18n ->> 'it') order by c.sort)
                          from enrollment_option x
                          join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                          where x.enrollment_id = e.id and x.removed_at is null), '{}') as choices
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.person_id = $1 order by e.created_at desc",
    )
    .bind(person)
    .bind(locale)
    .all()
    .await
}

/// Le rate degli addebiti di queste persone.
pub async fn installments(people: &[Uuid]) -> laravel::Result<Vec<Uuid>> {
    // SQL: join sull'addebito
    crate::sql::query(
        "select i.id from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.person_id = any($1)",
    )
    .bind(people)
    .scalar_all()
    .await
}
