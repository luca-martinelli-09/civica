//! La chiusura di una carica (dimissioni, fine mandato), con i ruoli che concedeva.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, GovernancePolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfficeEnd {
    #[schema(value_type = NaiveDate)]
    pub ended_on: laravel::time::civil::Date,
    pub end_reason: Option<String>,
}

/// Chiude una carica (dimissioni, fine mandato). Permesso `governance.manage`.
#[utoipa::path(post, path = "/offices/{office}/ending", tag = "governance", params(("office" = Uuid, Path)),
    request_body = OfficeEnd, security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(e): Valid<OfficeEnd>,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    super::offices::may_revoke(&current, id).await?;
    use models::Office;
    let ended = e.ended_on;
    let done = update!(Office::query()
        .filter(Office::id.eq(id) & Office::ended_on.is_null() & Office::starts_on.le(ended)) {
        ended_on: ended,
        end_reason: e.end_reason.as_deref().map(str::trim).filter(|r| !r.is_empty()),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    // i ruoli concessi dalla carica finiscono con lei: chiusa oggi, da subito e non da domani
    let today = crate::support::time::from_naive(crate::tenancy::today().await?);
    let last = if ended == today {
        ended
            .yesterday()
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        ended
    };
    let given = models::RoleAssignment::query().filter(models::RoleAssignment::office_id.eq(id));
    given
        .clone()
        .filter(models::RoleAssignment::valid_from.gt(last))
        .delete()
        .await?;
    given
        .update_values(values! {
            valid_to: db::raw!("least(coalesce(valid_to, {last}), {last})"),
        })
        .await?;
    Ok(NoContent)
}
