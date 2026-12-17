//! Chi insegna anche senza orario: gli allievi assegnati senza orario nei corsi individuali e i corsi
//! collettivi di cui è insegnante. L'insegnante ne mette l'orario da sé
//! (`enrollment_assignments::store`, `offer_schedules::store`).

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::teaching::{TaughtCourse, TaughtPupil};
use crate::actions::offers::Teacher;
use crate::auth::CurrentAccount;
use crate::models::OfferPolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Teaching {
    /// Chi insegna: la persona dell'account.
    pub person_id: Uuid,
    pub pupils: Vec<TaughtPupil>,
    pub courses: Vec<TaughtCourse>,
}

/// I miei allievi (assegnazioni in corso) e i miei corsi collettivi, con il loro orario se c'è.
/// Basta l'accesso: ognuno vede solo i propri.
#[utoipa::path(get, path = "/teaching", tag = "register", security(("session" = [])),
    responses((status = 200, body = Teaching)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<Teaching>> {
    let locale = &current.tenant.default_locale;
    let pupils = crate::actions::data::teaching::pupils(current.person_id, locale).await?;
    let courses = crate::actions::data::teaching::courses(current.person_id, locale).await?;
    Ok(Json(Teaching {
        person_id: current.person_id,
        pupils,
        courses,
    }))
}

/// Chi può insegnare (incarico in corso, o insegna già), solo col nome: per scegliere l'insegnante
/// senza vedere l'anagrafica. Permesso `person.read` o `offer.read`.
#[utoipa::path(get, path = "/teachers", tag = "register", security(("session" = [])),
    responses((status = 200, body = Vec<Teacher>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Teacher>>> {
    current.authorize(OfferPolicy::browse, ()).await?;
    Ok(Json(crate::actions::data::teaching::teachers().await?))
}
