//! Il maestro concede il recupero di una lezione anche fuori dalla regola del registro. La logica
//! dei recuperi è in `actions::recoveries`.

use crate::http::Valid;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::recoveries::{AbsenceNoticed, facts, period, policy_of};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Occurrence, OccurrencePolicy};
use crate::permissions::{RECOVERY_GRANT, has};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct GrantInput {
    pub person_id: Uuid,
}

/// Il maestro concede il recupero di una lezione a una persona dell'elenco, anche fuori dalla
/// regola. Permesso `recovery.grant`, su una lezione che può registrare.
#[utoipa::path(post, path = "/occurrences/{occurrence}/recovery-grants", tag = "register", params(("occurrence" = Uuid, Path)),
    request_body = GrantInput, security(("session" = [])),
    responses((status = 201, body = AbsenceNoticed),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(occurrence): Params<Uuid>,
    Valid(g): Valid<GrantInput>,
) -> laravel::Result<Created<AbsenceNoticed>> {
    if !has(current.id, RECOVERY_GRANT).await? {
        return Err(AppError::Forbidden(RECOVERY_GRANT).into());
    }
    let o = Occurrence::find(occurrence)
        .await?
        .ok_or(AppError::NotFound)?;
    current.authorize(OccurrencePolicy::record, &o).await?;
    let (offer, enrollment, _, day) = facts(occurrence, g.person_id).await?;
    let policy = policy_of(offer).await?;
    let expires_on = policy
        .expires_at_period_end
        .then(|| period(day, policy.period_months).1);
    let made = crate::actions::data::recovery_grants::grant(
        enrollment,
        occurrence,
        current.person_id,
        expires_on,
    )
    .await?;
    if made == 0 {
        return Err(AppError::OccurrenceInvalid("il recupero c'è già".into()).into());
    }
    Ok(Created(AbsenceNoticed {
        recovery: true,
        expires_on,
    }))
}
