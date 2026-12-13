//! Le versioni del codice di condotta di un'entità.

use crate::http::Valid;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::safeguarding::ConductCode;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::SafeguardingPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ConductCodeInput {
    pub title: String,
    pub body: String,
    pub renew_months: Option<i32>,
}

/// Pubblica una nuova versione del codice di condotta: da quel momento va riaccettata.
/// Permesso `safeguarding.manage`.
#[utoipa::path(post, path = "/legal-entities/{legal_entity}/conduct-codes", tag = "safeguarding",
    params(("legal_entity" = Uuid, Path)), request_body = ConductCodeInput, security(("session" = [])),
    responses((status = 201, body = ConductCode), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(entity): Params<Uuid>,
    Valid(c): Valid<ConductCodeInput>,
) -> laravel::Result<Created<ConductCode>> {
    if c.title.trim().is_empty() || c.body.trim().is_empty() {
        return Err(AppError::SafeguardingInvalid("titolo e testo".into()).into());
    }
    if c.renew_months.is_some_and(|m| m <= 0) {
        return Err(AppError::SafeguardingInvalid("rinnovo".into()).into());
    }
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    let code = crate::actions::data::conduct_codes::create(
        entity,
        c.title.trim(),
        c.body.trim(),
        c.renew_months,
    )
    .await?;
    Ok(Created(code))
}
