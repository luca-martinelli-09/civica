//! Le query di `http::handlers::portal_notices`.

use laravel::db::{self, col};
use uuid::Uuid;

/// La persona ha uno storico di consenso sull'informativa (dato o revocato).
pub async fn has_acted(person: Uuid, notice: Uuid) -> laravel::Result<bool> {
    db::table("consent")
        .filter(col("person_id").eq(person) & col("notice_id").eq(notice))
        .exists()
        .await
}
