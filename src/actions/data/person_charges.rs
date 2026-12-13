//! Le query di `http::handlers::person_charges`.

use laravel::db::{self, col};
use uuid::Uuid;

/// L'id della voce d'entrata col codice `code`.
pub async fn revenue_category_id(code: &str) -> laravel::Result<Option<Uuid>> {
    db::table("revenue_category")
        .filter(col("code").eq(code))
        .value("id")
        .await
}
