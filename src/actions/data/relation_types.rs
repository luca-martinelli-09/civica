//! Le query di `http::handlers::relation_types`.

use laravel::db;
use serde::Serialize;
use uuid::Uuid;

use crate::models;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RelationType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// `person` o `organization`.
    pub target: String,
    /// `person` o `organization`: chi sta dal lato di partenza.
    pub source: String,
    pub requires_document: bool,
    pub active: bool,
}

/// I tipi di relazione dell'ente, prima gli attivi, coi nomi nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<RelationType>> {
    db::table("relation_type")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["target", "source", "requires_document", "active"])
        .order_by(db::raw!("not active").asc())
        .order_by("name")
        .get()
        .await
}
