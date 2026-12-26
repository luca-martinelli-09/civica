//! Le query di `http::handlers::account_invitations`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Attiva l'account invitato con la password scelta, a nome dell'account stesso per l'audit;
/// dice quante righe ha toccato (0 se l'account non è più in attesa).
pub async fn activate(account_id: Uuid, hash: String) -> laravel::Result<u64> {
    // SQL: `set_config` dell'autore per l'audit
    crate::sql::query("select set_config('app.account_id', $1, true)")
        .bind(account_id.to_string())
        .exec()
        .await?;
    db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("invited"))
        // chi è nel cestino non entra
        .filter(db::raw!(
            "exists (select 1 from person p where p.id = account.person_id and p.deleted_at is null)"
        ))
        .update(values! {
            password_hash: hash,
            status: "active",
            email_verified_at: db::raw!("now()"),
        })
        .await
}

/// L'email di accesso di un account ancora in attesa.
pub async fn set_email(account_id: Uuid, email: &str) -> laravel::Result<u64> {
    db::table("account")
        .filter(col("id").eq(account_id) & col("status").eq("invited"))
        .update(values! { email: email })
        .await
}
