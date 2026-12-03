//! Le versioni del codice di condotta di un'entità.

use crate::http::Valid;
use crate::sql::Fetch as _;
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
    // SQL: la versione successiva nella stessa istruzione dell'inserimento
    let code: ConductCode = crate::sql::query(
        "insert into conduct_code (legal_entity_id, version, title, body, renew_months)
         values ($1, coalesce((select max(version) from conduct_code where legal_entity_id = $1), 0) + 1, $2, $3, $4)
         returning id, legal_entity_id, version, title, body, published_on, renew_months",
    )
    .bind(entity)
    .bind(c.title.trim())
    .bind(c.body.trim())
    .bind(c.renew_months).one()
    .await?;
    Ok(Created(code))
}
