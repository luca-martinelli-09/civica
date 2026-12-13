//! Le query di `http::handlers::checkin_accesses`.

use laravel::db::{self, col};
use uuid::Uuid;

/// La lista d'ingresso esiste.
pub async fn list_exists(list: Uuid) -> laravel::Result<bool> {
    db::table("checkin_list")
        .filter(col("id").eq(list))
        .exists()
        .await
}
