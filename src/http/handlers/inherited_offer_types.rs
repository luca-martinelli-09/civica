//! Gli stati che un tipo di offerta eredita se non ne ha di propri, col livello da cui vengono.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::offer_types::{default_attendance, default_occurrence};
use crate::auth::CurrentAccount;
use crate::http::handlers::offer_types::{AttendanceSetting, OccurrenceSetting, platform};
use crate::models::OfferTypePolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct InheritedStates {
    pub attendance: AttendanceSetting,
    pub occurrence: OccurrenceSetting,
}

/// Stati che un tipo eredita se non ne ha di propri, con il livello da cui vengono.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/offer-types/inherited", tag = "structure", security(("session" = [])),
    responses((status = 200, body = InheritedStates)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<InheritedStates>> {
    current.authorize(OfferTypePolicy::view_any, ()).await?;
    Ok(Json(InheritedStates {
        attendance: AttendanceSetting {
            states: default_attendance(),
            origin: platform(),
        },
        occurrence: OccurrenceSetting {
            states: default_occurrence(),
            origin: platform(),
        },
    }))
}
