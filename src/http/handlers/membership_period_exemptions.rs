//! L'esenzione dalla quota di un periodo coperto, con il motivo e la delibera.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_periods::locked;
use crate::http::handlers::memberships::Period;
use crate::models::MembershipPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Exemption {
    /// Perché il socio non paga la quota di questo periodo (es. socio onorario, volontario).
    pub reason: String,
    /// La delibera, se c'è.
    pub r#ref: Option<String>,
}

/// Il periodo è esente dalla quota: si distingue così da una quota che manca. Non vale per un
/// periodo con la sua quota (un addebito o il corso che la comprende): `membership.period_charged`.
/// Permesso `membership.admit`.
#[utoipa::path(put, path = "/memberships/{membership}/periods/{period}/exemption", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)),
    request_body = Exemption, security(("session" = [])),
    responses((status = 200, body = Period),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: motivo vuoto"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`membership.period_charged`")))]
pub async fn update(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
    Valid(e): Valid<Exemption>,
) -> laravel::Result<Json<Period>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let reason = e.reason.trim();
    if reason.is_empty() {
        return Err(AppError::MembershipInvalid.into());
    }
    let (mut row, _) = locked(id, period).await?;
    if row.charge_id.is_some() || row.enrollment_id.is_some() {
        return Err(AppError::MembershipPeriodCharged.into());
    }
    let reference = e.r#ref.as_deref().map(str::trim).filter(|r| !r.is_empty());
    update!(row {
        exempt_reason: Some(reason.to_owned()),
        exempt_ref: reference.map(str::to_owned),
    })
    .await?;
    Ok(Json(Period::from(row)))
}

/// Toglie l'esenzione: la quota del periodo torna da pagare. Permesso `membership.admit`.
#[utoipa::path(delete, path = "/memberships/{membership}/periods/{period}/exemption", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut row, _) = locked(id, period).await?;
    update!(row {
        exempt_reason: None::<String>,
        exempt_ref: None::<String>,
    })
    .await?;
    Ok(NoContent)
}
