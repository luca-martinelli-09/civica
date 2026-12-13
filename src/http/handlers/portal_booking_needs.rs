//! Cosa chiede la prenotazione di uno spazio dal portale per i minori della famiglia: la regola
//! delle firme dei tutori, le informative obbligatorie e, per ogni minore, se chi accede può
//! firmare, se c'è un altro tutore e a quali informative manca il consenso. Il controllo vero è
//! al momento di prenotare (`bookings::store`).

use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::booking_guardians::{given, minors, required_notices};
use crate::actions::portal::{OfferNotice, family};
use crate::actions::signatures::signing_guardians;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

#[derive(Serialize, utoipa::ToSchema)]
pub struct BookingNeeds {
    /// `one`, `one_with_declaration` o `both`, dallo spazio.
    pub guardian_signature_rule: String,
    /// Le informative obbligatorie dell'entità dello spazio; vuoto se in famiglia non ci sono minori.
    pub notices: Vec<OfferNotice>,
    /// I minori della famiglia (anche chi accede, se è minorenne).
    pub minors: Vec<MinorNeeds>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct MinorNeeds {
    pub person_id: Uuid,
    /// Chi accede è un suo tutore che può firmare: solo allora prenota per lui.
    pub can_sign: bool,
    /// Ha oggi un altro tutore che può firmare.
    pub other_guardian: bool,
    /// Le informative obbligatorie che non ha ancora accettato.
    pub missing_notices: Vec<Uuid>,
}

/// Regola dei tutori e consensi per i minori della famiglia di chi accede, per uno spazio che si
/// prenota. Basta l'accesso.
#[utoipa::path(get, path = "/portal/spaces/{space}/booking-needs", tag = "portal", params(("space" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = BookingNeeds), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
) -> laravel::Result<Json<BookingNeeds>> {
    let locale = &current.tenant.default_locale;
    let sp = crate::actions::bookings::space_of(space, locale).await?;
    let rule = crate::actions::bookings::rules_of(space)
        .await?
        .guardian_signature_rule;
    let people: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let minors = minors(&people).await?;
    let notices = if minors.is_empty() {
        vec![]
    } else {
        required_notices(sp.entity, locale).await?
    };
    let ids: Vec<Uuid> = notices.iter().map(|n| n.notice.id).collect();
    let mut out = vec![];
    for minor in minors {
        let guardians = signing_guardians(minor).await?;
        let given = given(minor, &ids).await?;
        out.push(MinorNeeds {
            person_id: minor,
            can_sign: guardians.contains(&current.person_id),
            other_guardian: guardians.iter().any(|g| *g != current.person_id),
            missing_notices: ids.iter().copied().filter(|n| !given.contains(n)).collect(),
        });
    }
    Ok(Json(BookingNeeds {
        guardian_signature_rule: rule,
        notices,
        minors: out,
    }))
}
