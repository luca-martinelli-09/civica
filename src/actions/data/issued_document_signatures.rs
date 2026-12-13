//! Le query di `http::handlers::issued_document_signatures`.

use laravel::db::{self, col};
use uuid::Uuid;

/// La persona a cui è emesso il documento, se c'è.
pub async fn ward(id: Uuid) -> laravel::Result<Option<Uuid>> {
    db::table("issued_document")
        .filter(col("id").eq(id) & col("person_id").is_not_null())
        .value("person_id")
        .await
}
