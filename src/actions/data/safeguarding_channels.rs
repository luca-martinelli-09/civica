//! Le query di `http::handlers::safeguarding_channels`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct ReportChannel {
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    pub officer_name: String,
    pub contact_email: Option<String>,
    /// Chi accede è il responsabile di questa entità: legge le segnalazioni.
    pub is_officer: bool,
}

/// Le entità con un responsabile in carica, per nome; `me` è la persona che accede.
pub async fn list(me: Uuid) -> laravel::Result<Vec<ReportChannel>> {
    db::table("safeguarding_officer as o")
        .join(
            "legal_entity as e",
            col("e.id").eq(col("o.legal_entity_id")),
        )
        .join("person as p", col("p.id").eq(col("o.person_id")))
        .select(["e.id as legal_entity_id", "e.name as legal_entity_name"])
        .add_select([
            db::raw!("p.first_name || ' ' || p.last_name").alias("officer_name"),
            db::raw!("coalesce(o.contact_email, p.email)").alias("contact_email"),
            db::raw!("o.person_id = {me}").alias("is_officer"),
        ])
        .filter(col("o.valid_to").is_null())
        .order_by("e.name")
        .get()
        .await
}
