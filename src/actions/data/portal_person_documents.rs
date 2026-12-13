//! Le query di `http::handlers::portal_person_documents`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct PortalDocumentType {
    pub id: Uuid,
    pub name: String,
    pub has_expiry: bool,
}

/// I tipi di documento attivi, col nome nella lingua `locale`.
pub async fn types(locale: &str) -> laravel::Result<Vec<PortalDocumentType>> {
    db::table("document_type")
        .select((
            "id",
            crate::models::name_in(locale).alias("name"),
            "has_expiry",
        ))
        .filter(col("active").eq(true))
        .order_by(crate::models::name_in(locale))
        .get()
        .await
}
