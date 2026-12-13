//! Le query di `http::handlers::stripe_webhooks`.

use laravel::db::{self, col, values};

/// Segna se l'account Stripe collegato può incassare.
pub async fn set_charges_enabled(account: &str, enabled: bool) -> laravel::Result<()> {
    db::table("platform.stripe_account")
        .filter(col("account_id").eq(account))
        .update(values! {
            charges_enabled: enabled,
            updated_at: laravel::now().timestamp(),
        })
        .await?;
    Ok(())
}
