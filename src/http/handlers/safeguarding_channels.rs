//! A chi si può segnalare: le entità con un responsabile in carica.

use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col};

use crate::auth::CurrentAccount;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct ReportChannel {
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    pub officer_name: String,
    pub contact_email: Option<String>,
    /// Chi accede è il responsabile di questa entità: legge le segnalazioni.
    pub is_officer: bool,
}

/// A chi si può segnalare: le entità con un responsabile in carica. Basta l'accesso.
#[utoipa::path(get, path = "/portal/safeguarding", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<ReportChannel>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ReportChannel>>> {
    let me = current.person_id;
    let rows = db::table("safeguarding_officer as o")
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
        .await?;
    Ok(Json(rows))
}
