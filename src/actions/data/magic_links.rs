//! Le query di `http::handlers::magic_links`.

use laravel::db::{self, col, values};
use uuid::Uuid;

/// Segna l'email dell'account attivo come verificata (se non lo era); dice quante righe ha toccato
/// (0 se l'account non è attivo).
pub async fn verify_email(account_id: Uuid) -> laravel::Result<u64> {
    db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("active"))
        .update(values! { email_verified_at: db::raw!("coalesce(email_verified_at, now())") })
        .await
}
