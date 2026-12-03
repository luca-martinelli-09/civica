//! Requisiti propri di un'offerta.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::offers::{Requirement, save_requirements};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::OfferPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RequirementsInput {
    pub requirements: Vec<Requirement>,
}

/// Requisiti propri dell'offerta (sostituiscono quelli del tipo con lo stesso codice).
/// Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/requirements", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = RequirementsInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"), (status = 400, body = ErrorBody, description = "`offer.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<RequirementsInput>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    save_requirements(&current, ("offer_id", id), &input.requirements).await?;
    Ok(NoContent)
}
