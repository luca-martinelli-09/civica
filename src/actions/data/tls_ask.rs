//! Le query di `http::handlers::tls_ask`.

use laravel::db::{self, col};

/// C'è un ente con l'indirizzo `slug`.
pub async fn tenant_exists(slug: Option<String>) -> laravel::Result<bool> {
    db::table("platform.tenant")
        .filter(col("slug").eq(slug) & col("status").ne("archived"))
        .exists()
        .await
}
