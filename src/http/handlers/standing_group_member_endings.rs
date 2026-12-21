//! L'uscita da un gruppo stabile: il periodo si chiude e resta nello storico.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update as save;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{StandingGroupMembership as Membership, StandingGroupMembershipPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LeaveInput {
    /// Ultimo giorno nel gruppo.
    #[schema(value_type = NaiveDate)]
    pub valid_to: laravel::time::civil::Date,
}

/// Esce dal gruppo: il periodo si chiude e resta nello storico. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{standing_group_member}/ending", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    request_body = LeaveInput, security(("session" = [])),
    responses((status = 204, description = "Chiuso"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(l): Valid<LeaveInput>,
) -> laravel::Result<NoContent> {
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    leave(id, l.valid_to).await?;
    Ok(NoContent)
}

/// Chiude il periodo in corso con l'ultimo giorno nel gruppo; lo usa anche l'uscita in blocco.
pub(crate) async fn leave(id: Uuid, valid_to: laravel::time::civil::Date) -> Result<(), AppError> {
    let mut membership = Membership::query()
        .filter(Membership::id.eq(id) & Membership::valid_to.is_null())
        .filter(Membership::valid_from.le(valid_to))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    save!(membership { valid_to }).await?;
    Ok(())
}
