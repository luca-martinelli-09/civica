//! Le query di `http::handlers::public_unsubscribes`.

use laravel::db::{self, col};
use uuid::Uuid;

/// La categoria del link di disiscrizione con questa impronta.
pub async fn category(hash: Vec<u8>) -> laravel::Result<Option<String>> {
    db::table("unsubscribe_token")
        .filter(col("token_hash").eq(hash))
        .value("category")
        .await
}

/// La persona e la categoria del link di disiscrizione con questa impronta.
pub async fn find(hash: Vec<u8>) -> laravel::Result<Option<(Uuid, String)>> {
    db::table("unsubscribe_token")
        .select(["person_id", "category"])
        .filter(col("token_hash").eq(hash))
        .first()
        .await
}
