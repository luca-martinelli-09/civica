//! Chi chiede: `GET /me`, l'account e la persona della sessione.

use laravel::http::Json;

use crate::actions::data::me::Me;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Account e persona collegati alla sessione.
#[utoipa::path(get, path = "/me", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Me),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn show(account: CurrentAccount) -> laravel::Result<Json<Me>> {
    let mut me = crate::actions::data::me::find(
        account.id,
        &account.tenant.slug,
        account.two_factor_setup_required,
        account.tenant.read_only,
        &account.tenant.default_locale,
    )
    .await?;
    me.permissions = crate::permissions::held(account.id, crate::permissions::CATALOG).await?;
    Ok(Json(me))
}
