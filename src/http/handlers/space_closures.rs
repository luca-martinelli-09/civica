//! Chiusure di uno spazio (e dei sottospazi) per un periodo: festività, manutenzione, uso del
//! Comune.

use crate::http::Valid;
use laravel::http::{Created, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::spaces::{occupy, release};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::SpacePolicy;
use crate::support::time::to_utc;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ClosureInput {
    #[schema(value_type = DateTime<Utc>)]
    pub starts_at: laravel::time::Timestamp,
    #[schema(value_type = DateTime<Utc>)]
    pub ends_at: laravel::time::Timestamp,
    pub reason: String,
}

/// Chiude uno spazio (e i sottospazi) per un periodo: festività, manutenzione, uso del Comune.
/// Permesso `structure.manage`.
#[utoipa::path(post, path = "/spaces/{space}/closures", tag = "structure", params(("space" = Uuid, Path)),
    request_body = ClosureInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 409, body = ErrorBody, description = "`space.busy`"),
              (status = 400, body = ErrorBody, description = "`space.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
    Valid(c): Valid<ClosureInput>,
) -> laravel::Result<Created<Saved>> {
    if c.reason.trim().is_empty() {
        return Err(AppError::SpaceInvalid("motivo della chiusura".into()).into());
    }
    current.authorize(SpacePolicy::manage, ()).await?;
    let (starts_at, ends_at) = (to_utc(c.starts_at), to_utc(c.ends_at));
    let id = crate::actions::data::space_closures::insert(
        space,
        starts_at,
        ends_at,
        c.reason.trim(),
        current.id,
    )
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        Some(db) if db.is_check_violation() => {
            AppError::SpaceInvalid("la fine viene dopo l'inizio".into())
        }
        _ => e.into(),
    })?;
    occupy(space, starts_at, ends_at, "closure", id).await?;
    Ok(Created(Saved { id }))
}

/// Toglie una chiusura e libera lo spazio. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/space-closures/{space_closure}", tag = "structure", params(("space_closure" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(SpacePolicy::manage, ()).await?;
    release("closure", id).await?;
    let done = crate::actions::data::space_closures::delete(id).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Modifica periodo e motivo di una chiusura; lo spazio resta quello. Permesso `structure.manage`.
#[utoipa::path(put, path = "/space-closures/{space_closure}", tag = "structure", params(("space_closure" = Uuid, Path)),
    request_body = ClosureInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`space.invalid`"), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`space.busy`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<ClosureInput>,
) -> laravel::Result<NoContent> {
    if c.reason.trim().is_empty() {
        return Err(AppError::SpaceInvalid("motivo della chiusura".into()).into());
    }
    current.authorize(SpacePolicy::manage, ()).await?;
    let (starts_at, ends_at) = (to_utc(c.starts_at), to_utc(c.ends_at));
    if ends_at <= starts_at {
        return Err(AppError::SpaceInvalid("la fine viene dopo l'inizio".into()).into());
    }
    let space =
        crate::actions::data::space_closures::update(id, starts_at, ends_at, c.reason.trim())
            .await?
            .ok_or(AppError::NotFound)?;
    release("closure", id).await?;
    occupy(space, starts_at, ends_at, "closure", id).await?;
    Ok(NoContent)
}
