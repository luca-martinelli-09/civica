//! La lingua dell'account, per le sue email e per l'interfaccia.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Valid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::tenant_language::check;
use crate::models::Account;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LocaleInput {
    /// `it`, `en`, `de`; assente = quella dell'ente.
    pub locale: Option<String>,
}

/// La lingua dell'account (interfaccia ed email).
#[utoipa::path(put, path = "/me/locale", tag = "auth", request_body = LocaleInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`locale.unsupported`")))]
pub async fn update(
    current: CurrentAccount,
    Valid(l): Valid<LocaleInput>,
) -> laravel::Result<NoContent> {
    if let Some(locale) = &l.locale {
        check(locale)?;
    }
    update!(Account::query().filter(Account::id.eq(current.id)) { locale: l.locale }).await?;
    Ok(NoContent)
}
