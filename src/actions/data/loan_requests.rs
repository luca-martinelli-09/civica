//! Le query di `http::handlers::loan_requests`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct LoanRequest {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub category: String,
    pub category_name: String,
    pub note: Option<String>,
    /// `open`, `fulfilled`, `rejected`.
    pub status: String,
    pub decision_note: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
}

pub(crate) const REQUESTS: &str =
    "select r.id, r.person_id, p.first_name || ' ' || p.last_name as person_name,
        c.code as category, coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it') as category_name,
        r.note, r.status, r.decision_note, r.created_at
     from loan_request r
     join person p on p.tenant_id = r.tenant_id and p.id = r.person_id
     join asset_category c on c.tenant_id = r.tenant_id and c.id = r.asset_category_id";

/// Le richieste aperte, dalle più vecchie, coi nomi nella lingua data.
pub async fn open(locale: &str) -> laravel::Result<Vec<LoanRequest>> {
    // SQL: persona e categoria dalle loro tabelle, date del contratto
    crate::sql::query_built(&format!(
        "{REQUESTS} where r.status = 'open' order by r.created_at"
    ))
    .bind(locale)
    .all()
    .await
}
