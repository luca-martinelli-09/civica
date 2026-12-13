//! Le query di `http::handlers::asset_labels`.

use laravel::db::{self, col};

/// Codice e nome dei beni non dismessi, solo di un'ubicazione se data, in ordine di codice.
pub async fn list(location: Option<&str>) -> laravel::Result<Vec<(String, String)>> {
    db::table("asset")
        .select(["code", "name"])
        .filter(col("disposed_on").is_null())
        .filter(location.map(|l| col("location").eq(l)))
        .order_by("code")
        .get()
        .await
}
