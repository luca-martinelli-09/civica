//! La decisione su una domanda di ammissione: approvata entra nel libro soci, respinta resta col motivo.

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::memberships::{Admittee, NewMembership, insert_membership};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_applications::{pending, require_signatures};
use crate::http::handlers::memberships::Saved;
use crate::models::{MembershipApplication, MembershipPolicy};
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Decision {
    pub approve: bool,
    #[schema(value_type = NaiveDate)]
    pub decided_on: laravel::time::civil::Date,
    /// Delibera: obbligatoria per approvare con la modalità `board_resolution`.
    pub decision_ref: Option<String>,
    /// Obbligatorio per respingere.
    pub rejection_reason: Option<String>,
}

/// Decide una domanda: approvata, il socio entra nel libro con la data e la delibera; respinta,
/// resta con il motivo. Permesso `membership.admit`.
#[utoipa::path(post, path = "/membership-applications/{membership_application}/decision", tag = "members",
    params(("membership_application" = Uuid, Path)), request_body = Decision, security(("session" = [])),
    responses((status = 200, body = Saved, description = "Socio creato (o domanda respinta: id della domanda)"),
              (status = 400, body = ErrorBody, description = "`membership.resolution_required`, `membership.invalid`, `membership.signatures_missing`"),
              (status = 404, body = ErrorBody, description = "`not_found`: domanda inesistente o già decisa")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<Decision>,
) -> laravel::Result<Json<Saved>> {
    let reference = d
        .decision_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut application, type_id, mode) = pending(id).await?;
    if !d.approve {
        let reason = d
            .rejection_reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(AppError::MembershipInvalid)?;
        update!(application {
            status: "rejected",
            decided_on: d.decided_on,
            decision_ref: reference,
            rejection_reason: reason,
        })
        .await?;
        return Ok(Json(Saved { id }));
    }
    if mode == "board_resolution" && reference.is_none() {
        return Err(AppError::ResolutionRequired.into());
    }
    let member = approve(application, type_id, d.decided_on, reference).await?;
    Ok(Json(Saved { id: member }))
}

/// Approva una domanda in attesa (già bloccata da `pending`): il socio entra nel libro con la data
/// e la delibera. Lo usa anche l'approvazione in blocco.
pub(crate) async fn approve(
    mut application: MembershipApplication,
    type_id: Uuid,
    decided_on: laravel::time::civil::Date,
    reference: Option<&str>,
) -> Result<Uuid, AppError> {
    require_signatures(&application, type_id).await?;
    let id = application.id;
    update!(application {
        status: "approved",
        decided_on: decided_on,
        decision_ref: reference,
    })
    .await?;
    let category = application.category.clone().unwrap_or_default();
    insert_membership(&NewMembership {
        legal_entity_id: application.legal_entity_id,
        admittee: Admittee {
            person_id: application.person_id,
            organization_id: application.organization_id,
            representative_person_id: application.representative_person_id,
        },
        membership_type_id: type_id,
        category: &category,
        admitted_on: to_naive(decided_on),
        admission_ref: reference,
        ratified_on: Some(to_naive(decided_on)),
        application_id: Some(id),
    })
    .await
}
