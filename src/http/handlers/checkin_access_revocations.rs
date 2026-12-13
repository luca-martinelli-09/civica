//! La revoca di un codice d'accesso dei volontari di una lista d'ingresso.

use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, SpacePolicy};

/// Revoca un codice d'accesso. Permesso `structure.manage`.
#[utoipa::path(post, path = "/checkin-accesses/{checkin_access}/revocation", tag = "bookings", params(("checkin_access" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(SpacePolicy::manage, ()).await?;
    let done = models::CheckinAccess::query()
        .filter(models::CheckinAccess::id.eq(id))
        .filter(models::CheckinAccess::revoked_at.is_null())
        .update_values(values! { revoked_at: db::raw!("now()") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
