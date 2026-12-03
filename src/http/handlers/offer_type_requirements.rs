//! Requisiti di un tipo di offerta, validi per tutte le sue offerte.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::offers::save_requirements;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::offer_requirements::RequirementsInput;
use crate::models::OfferPolicy;

/// Requisiti di un tipo di offerta, validi per tutte le sue offerte. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offer-types/{offer_type}/requirements", tag = "offers", params(("offer_type" = Uuid, Path)),
    request_body = RequirementsInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"), (status = 400, body = ErrorBody, description = "`offer.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<RequirementsInput>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    save_requirements(&current, ("offer_type_id", id), &input.requirements).await?;
    Ok(NoContent)
}
