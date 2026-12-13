//! Cronologia della persona: note datate degli operatori e fatti registrati (eventi di dominio),
//! dalla più recente; le note fissate restano in cima.

use laravel::http::Json;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::PERSON_READ;

pub use crate::actions::data::timeline::{TimelineContact, TimelineItem};

/// Cronologia di una persona. Le note "solo l'autore" degli altri non compaiono. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/timeline", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<TimelineItem>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<TimelineItem>>> {
    let person = person.id;
    current.require(PERSON_READ).await?;
    let items =
        crate::actions::data::timeline::list(person, current.id, &current.tenant.default_locale)
            .await?;
    Ok(Json(items))
}
