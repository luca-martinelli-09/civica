//! Le query di `http::handlers::consistency_check_people`.

use laravel::db::{self, col};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct FlaggedPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
}

/// La condizione e i parametri del controllo, se esiste.
pub async fn check(id: Uuid) -> laravel::Result<Option<(Value, Value)>> {
    db::table("consistency_check")
        .select(["condition", "params"])
        .filter(col("id").eq(id))
        .first()
        .await
}

/// Le persone in vita, non cancellate né fuse, per cognome e nome.
pub async fn living() -> laravel::Result<Vec<FlaggedPerson>> {
    db::table("person")
        .select(["id", "first_name", "last_name"])
        .filter(col("deleted_at").is_null() & col("merged_into_person_id").is_null())
        .filter(col("deceased_on").is_null())
        .order_by("last_name")
        .order_by("first_name")
        .get()
        .await
}
