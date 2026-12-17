//! Gli insegnanti di un corso collettivo: tengono le lezioni del corso e ne mettono l'orario.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::offers::Teacher;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::OfferPolicy;

/// Gli insegnanti del corso. Permesso `person.read` o `offer.read`.
#[utoipa::path(get, path = "/offers/{offer}/teachers", tag = "register", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Teacher>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<Teacher>>> {
    let offer = offer.id;
    current.authorize(OfferPolicy::view, &offer).await?;
    let rows = crate::actions::data::offer_teachers::list(offer).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TeachersInput {
    pub person_ids: Vec<Uuid>,
}

/// Sostituisce gli insegnanti del corso: tengono le lezioni del corso (tutti gli iscritti fra
/// presenti e assenti) e ne possono mettere l'orario. Permesso `offer.manage`, o
/// `assignment.write` su tutto l'ente.
#[utoipa::path(put, path = "/offers/{offer}/teachers", tag = "register", params(("offer" = Uuid, Path)),
    request_body = TeachersInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(t): Valid<TeachersInput>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::schedule, ()).await?;
    crate::actions::data::offer_teachers::remove_others(offer, &t.person_ids).await?;
    if !t.person_ids.is_empty() {
        crate::actions::data::offer_teachers::add(offer, &t.person_ids)
            .await
            .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
                true => AppError::NotFound,
                false => e.into(),
            })?;
    }
    Ok(NoContent)
}
