//! Le query di `http::handlers::family_signups`.

use laravel::db::{self, col, values};
use uuid::Uuid;

/// Accende o spegne la registrazione delle famiglie dell'ente.
pub async fn set_enabled(tenant: Uuid, enabled: bool) -> laravel::Result<()> {
    db::table("platform.tenant")
        .filter(col("id").eq(tenant))
        .update(values! { family_signup: enabled })
        .await?;
    Ok(())
}
