//! Le query di `http::handlers::notification_preferences`.

use laravel::db::{self, col};
use uuid::Uuid;

/// La scelta della persona per la categoria; assente se non l'ha mai cambiata.
pub async fn enabled(person: Uuid, category: &str) -> laravel::Result<Option<bool>> {
    db::table("notification_preference")
        .filter(col("person_id").eq(person) & col("category").eq(category))
        .value("enabled")
        .await
}
