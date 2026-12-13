//! Le query di `http::handlers::person_passes`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Pass {
    pub id: Uuid,
    pub offer_name: String,
    /// Assente = abbonamento senza limite di ingressi.
    pub units_total: Option<i32>,
    pub used: i64,
    pub remaining: Option<i64>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    #[sqlx(json)]
    pub space_ids: Vec<Uuid>,
}

const PASSES: &str = "select t.id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name, t.units_total,
            coalesce((select sum(u.units) from pass_use u where u.pass_id = t.id), 0)::bigint as used,
            (t.units_total - coalesce((select sum(u.units) from pass_use u where u.pass_id = t.id), 0))::bigint as remaining,
            t.valid_from, t.valid_to, t.space_ids
     from pass t
     join enrollment e on e.tenant_id = t.tenant_id and e.id = t.enrollment_id
     join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id";

/// I titoli d'ingresso vivi della persona, dalla scadenza più lontana.
pub async fn list(person: Uuid, locale: &str) -> laravel::Result<Vec<Pass>> {
    // SQL: il query builder non legge il jsonb di `space_ids` in un `Vec`
    crate::sql::query_built(&format!(
        "{PASSES} where t.person_id = $1 and e.status in ('active', 'trial') order by t.valid_to desc"
    ))
    .bind(person)
    .bind(locale)
    .all()
    .await
}
