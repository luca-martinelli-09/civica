//! Le query di `http::handlers::relationship_types`.

use laravel::db;
use serde::Serialize;
use uuid::Uuid;

use crate::models;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RelationshipType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub min_age: Option<i16>,
    pub guardian_consent_under: Option<i16>,
    /// `one` (basta un tutore), `one_with_declaration` (uno che dichiara l'accordo dell'altro),
    /// `both` (tutti i tutori che possono firmare).
    pub guardian_consent_rule: String,
    pub active: bool,
}

/// I tipi di rapporto dell'ente, col nome nella lingua indicata.
pub async fn list(locale: &str) -> laravel::Result<Vec<RelationshipType>> {
    db::table("relationship_type")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select([
            "min_age",
            "guardian_consent_under",
            "guardian_consent_rule",
            "active",
        ])
        .order_by(db::raw!("not active").asc())
        .order_by("name")
        .get()
        .await
}
