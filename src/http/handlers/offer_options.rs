//! Opzioni e scelte di un'offerta.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::offers::{OfferOption, save_options};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::OfferPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OptionsInput {
    pub options: Vec<OfferOption>,
}

/// Opzioni e scelte dell'offerta, per codice: si aggiungono, si modificano, e quelle che non ci sono
/// più si tolgono se nessuna iscrizione le usa. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/options", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = OptionsInput, security(("session" = [])),
    responses((status = 204, description = "Salvate"),
              (status = 400, body = ErrorBody, description = "`offer.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`offer.choice_in_use`")))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(input): Valid<OptionsInput>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    save_options(&current.tenant.default_locale, offer, &input.options).await?;
    Ok(NoContent)
}
