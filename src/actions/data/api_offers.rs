//! Le query di `http::handlers::api_offers`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ApiOffer {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
}

/// Le offerte dell'ente col nome nella lingua data, per data d'inizio e codice.
pub async fn list(locale: &str, allowed: Option<&[Uuid]>) -> laravel::Result<Vec<ApiOffer>> {
    // SQL: date chrono del contratto, `nulls last`
    crate::sql::query(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, status, starts_on, ends_on
         from offer where $2::uuid[] is null or id = any($2) order by starts_on nulls last, code",
    )
    .bind(locale).bind(allowed).all()
    .await
}
