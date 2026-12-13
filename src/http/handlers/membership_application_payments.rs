//! La quota pagata su una domanda con ammissione al pagamento: il socio entra subito.

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::memberships::{Admittee, NewMembership, insert_membership};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_applications::{pending, require_signatures};
use crate::http::handlers::memberships::Saved;
use crate::membership::{self, Duration};
use crate::models::{MembershipPeriod, MembershipPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Payment {
    #[schema(value_type = NaiveDate)]
    pub paid_on: laravel::time::civil::Date,
}

/// Quota pagata su una domanda con ammissione al pagamento: il socio entra subito, con il periodo
/// coperto, e compare fra quelli da ratificare. Gli incassi veri arrivano con F4 e chiameranno
/// questo stesso passaggio. Permesso `membership.admit`.
#[utoipa::path(post, path = "/membership-applications/{membership_application}/payment", tag = "members",
    params(("membership_application" = Uuid, Path)), request_body = Payment, security(("session" = [])),
    responses((status = 200, body = Saved, description = "Socio creato"),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: il tipo non ammette al pagamento; `membership.signatures_missing`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<Payment>,
) -> laravel::Result<Json<Saved>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut application, type_id, mode) = pending(id).await?;
    if mode != "on_payment_with_ratification" {
        return Err(AppError::MembershipInvalid.into());
    }
    require_signatures(&application, type_id).await?;
    update!(application {
        status: "approved",
        decided_on: p.paid_on,
    })
    .await?;
    let category = application.category.clone().unwrap_or_default();
    let member = insert_membership(&NewMembership {
        legal_entity_id: application.legal_entity_id,
        admittee: Admittee {
            person_id: application.person_id,
            organization_id: application.organization_id,
            representative_person_id: application.representative_person_id,
        },
        membership_type_id: type_id,
        category: &category,
        admitted_on: to_naive(p.paid_on),
        admission_ref: None,
        ratified_on: None,
        application_id: Some(id),
    })
    .await?;
    let (kind, months, days, fixed_start, rollover) =
        crate::actions::data::membership_applications::type_duration(type_id).await?;
    let (starts_on, ends_on) = membership::period_for(
        kind == "rolling",
        Duration { months, days },
        fixed_start.as_deref(),
        rollover.as_deref(),
        to_naive(p.paid_on),
    )
    .ok_or(AppError::MembershipInvalid)?;
    create!(MembershipPeriod {
        membership_id: member,
        membership_type_id: type_id,
        starts_on: from_naive(starts_on),
        ends_on: from_naive(ends_on),
        source: "payment",
    })
    .await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(member), today, "pagamento della quota").await?;
    Ok(Json(Saved { id: member }))
}
