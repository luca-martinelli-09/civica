//! Chiusure di uno spazio (e dei sottospazi) per un periodo: festività, manutenzione, uso del
//! Comune.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::db::{self, col};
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
    // SQL: gli istanti sono `timestamp` in UTC, da un parametro con fuso
    let id: Uuid = crate::sql::query(
        "insert into space_closure (space_id, starts_at, ends_at, reason, created_by_account_id)
         values ($1, $2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC', $4, $5) returning id",
    )
    .bind(space)
    .bind(starts_at)
    .bind(ends_at)
    .bind(c.reason.trim())
    .bind(current.id)
    .scalar_one()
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
    let done = db::table("space_closure")
        .filter(col("id").eq(id))
        .delete()
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
