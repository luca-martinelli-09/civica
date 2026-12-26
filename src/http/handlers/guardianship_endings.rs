//! La chiusura di una tutela in corso: oggi, con un motivo; resta nello storico e nell'audit.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use serde_json::json;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::events;
use crate::http::handlers::guardianships::open;
use crate::models::{EndReason, Guardianship, GuardianshipPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EndGuardianship {
    pub end_reason: EndReason,
}

/// Chiude oggi una tutela in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/guardianships/{guardianship}/ending", tag = "persons", params(("guardianship" = Uuid, Path)),
    request_body = EndGuardianship, security(("session" = [])),
    responses((status = 204, description = "Chiusa"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o già chiusa")))]
pub async fn store(
    current: CurrentAccount,
    guardianship: Guardianship,
    Valid(req): Valid<EndGuardianship>,
) -> laravel::Result<NoContent> {
    current.authorize(GuardianshipPolicy::update, ()).await?;
    let mut guardianship = open(guardianship)?;
    let id = guardianship.id;
    crate::models::Person::find(guardianship.ward_id)
        .await?
        .ok_or(crate::error::AppError::NotFound)?;
    let today = crate::support::time::from_naive(crate::tenancy::today().await?);
    let valid_to = today.max(guardianship.valid_from);
    update!(guardianship {
        valid_to,
        end_reason: req.end_reason,
        // `valid_to` è oggi compreso: senza questi il tutore entrerebbe fino a mezzanotte
        can_view: false,
        can_enroll: false,
        can_pay: false,
        can_sign: false,
        receives_communications: false,
    })
    .await?;
    events::emit(
        "guardianship.ended",
        "guardianship",
        id,
        json!({"end_reason": req.end_reason}),
    )
    .await?;
    Ok(NoContent)
}
