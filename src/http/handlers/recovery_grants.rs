//! Il maestro concede il recupero di una lezione anche fuori dalla regola del registro. La logica
//! dei recuperi è in `actions::recoveries`.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::Created;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::recoveries::{AbsenceNoticed, facts, period, policy_of};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{RECOVERY_GRANT, has};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct GrantInput {
    pub person_id: Uuid,
}

/// Il maestro concede il recupero di una lezione a una persona dell'elenco, anche fuori dalla
/// regola. Permesso `recovery.grant`.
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
    let (offer, enrollment, _, day) = facts(occurrence, g.person_id).await?;
    let policy = policy_of(offer).await?;
    let expires_on = policy
        .expires_at_period_end
        .then(|| period(day, policy.period_months).1);
    // SQL: upsert con una `where`: si riapre solo un diritto annullato, e l'esito lo dice
    let made = crate::sql::query(
        "insert into recovery_credit (enrollment_id, source_occurrence_id, reason, granted_by_person_id, expires_on)
         values ($1, $2, 'granted', $3, $4)
         on conflict (tenant_id, source_occurrence_id, enrollment_id)
             do update set status = 'open', reason = 'granted', granted_by_person_id = $3, expires_on = $4
             where recovery_credit.status = 'void'",
    )
    .bind(enrollment)
    .bind(occurrence)
    .bind(current.person_id)
    .bind(expires_on).exec()
    .await?;
    if made == 0 {
        return Err(AppError::OccurrenceInvalid("il recupero c'è già".into()).into());
    }
    Ok(Created(AbsenceNoticed {
        recovery: true,
        expires_on,
    }))
}
