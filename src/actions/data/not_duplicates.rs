//! Le query di `http::handlers::not_duplicates`.

use laravel::db::{self, values};
use uuid::Uuid;

/// Segna la coppia di persone (`a` < `b`) come non doppione, se non lo è già.
pub async fn insert(a: Uuid, b: Uuid, by_account_id: Uuid) -> laravel::Result<u64> {
    db::table("person_not_duplicate")
        .insert_or_ignore(values! {
            person_id: a,
            other_person_id: b,
            by_account_id: by_account_id,
        })
        .await
}
