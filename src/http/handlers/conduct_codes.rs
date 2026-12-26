//! Le versioni del codice di condotta di un'entità.

use crate::http::Valid;
use laravel::http::{Created, NoContent};
use laravel::model::update as save;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::removals;
use crate::actions::safeguarding::ConductCode;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, SafeguardingPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ConductCodeInput {
    pub title: String,
    pub body: String,
    pub renew_months: Option<i32>,
}

fn check(c: &ConductCodeInput) -> Result<(), AppError> {
    if c.title.trim().is_empty() || c.body.trim().is_empty() {
        return Err(AppError::SafeguardingInvalid("titolo e testo".into()));
    }
    if c.renew_months.is_some_and(|m| m <= 0) {
        return Err(AppError::SafeguardingInvalid("rinnovo".into()));
    }
    Ok(())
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
    check(&c)?;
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

/// Elimina una versione che nessuno ha accettato: torna in vigore la precedente. Permesso `safeguarding.manage`.
#[utoipa::path(delete, path = "/conduct-codes/{conduct_code}", tag = "safeguarding", params(("conduct_code" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`conduct_code.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    removals::refuse_if_linked(
        "conduct_acceptance",
        "conduct_code_id",
        id,
        "conduct_code.in_use",
    )
    .await?;
    removals::remove("conduct_code", id, "conduct_code.in_use").await?;
    Ok(NoContent)
}

/// Corregge una versione che nessuno ha ancora accettato; poi se ne pubblica una nuova. Permesso
/// `safeguarding.manage`.
#[utoipa::path(put, path = "/conduct-codes/{conduct_code}", tag = "safeguarding", params(("conduct_code" = Uuid, Path)),
    request_body = ConductCodeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 400, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`conduct_code.in_use`")))]
pub async fn update(
    current: CurrentAccount,
    code: models::ConductCode,
    Valid(c): Valid<ConductCodeInput>,
) -> laravel::Result<NoContent> {
    check(&c)?;
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    // bloccato: chi lo accetta intanto aspetta, e non firma un testo che sta cambiando
    let mut code = models::ConductCode::query()
        .filter(models::ConductCode::id.eq(code.id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    removals::refuse_if_linked(
        "conduct_acceptance",
        "conduct_code_id",
        code.id,
        "conduct_code.in_use",
    )
    .await?;
    save!(code {
        title: c.title.trim(),
        body: c.body.trim(),
        renew_months: c.renew_months,
    })
    .await?;
    Ok(NoContent)
}
