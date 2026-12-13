//! Le query di `http::handlers::widgets`.

use laravel::db::{self, col};

/// Se c'è uno spazio o evento con quel codice, prenotabile e aperto a tutti.
pub async fn public_space_exists(code: &str) -> laravel::Result<bool> {
    db::table("space")
        .filter(col("code").eq(code))
        .filter(col("booking_status").is_in(["published", "hidden"]))
        .filter(col("booking_access").eq("public"))
        .exists()
        .await
}
