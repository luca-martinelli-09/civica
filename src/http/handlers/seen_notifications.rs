//! Le comunicazioni viste nel centro notifiche: tutte quelle ricevute fin qui.

use laravel::http::NoContent;

use crate::actions::data::notifications as data;
use crate::auth::CurrentAccount;

/// Segna come viste tutte le comunicazioni ricevute fin qui. Basta l'accesso.
#[utoipa::path(post, path = "/notifications/seen", tag = "portal", security(("session" = [])),
    responses((status = 204)))]
pub async fn store(current: CurrentAccount) -> laravel::Result<NoContent> {
    data::mark_seen(current.id).await?;
    Ok(NoContent)
}
