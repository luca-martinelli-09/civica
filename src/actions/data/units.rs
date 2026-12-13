//! Le query di `http::handlers::units`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::models;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Unit {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub legal_entity_id: Uuid,
    pub unit_type_id: Option<Uuid>,
    pub active: bool,
}

/// Le unità (tutte o solo le attive), per nome nella lingua dell'ente.
pub async fn sections(locale: &str, only_active: bool) -> Result<Vec<Unit>, AppError> {
    Ok(db::table("section")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["legal_entity_id", "unit_type_id", "active"])
        .when(only_active, |q| q.filter(col("active").eq(true)))
        .order_by(db::raw!("not active"))
        .order_by("name")
        .get()
        .await?)
}
