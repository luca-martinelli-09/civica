//! Le preferenze delle notifiche di chi accede: le categorie facoltative (gli avvisi e il riepilogo serale).

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use serde::Serialize;

use crate::actions::notifications::set;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::{ENROLLMENT_WRITE, has};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Preference {
    /// `news` (avvisi dell'associazione), `digest` (riepilogo serale per chi gestisce le iscrizioni).
    pub category: String,
    pub enabled: bool,
}

/// Le preferenze di chi accede: le categorie facoltative che lo riguardano. Basta l'accesso.
#[utoipa::path(get, path = "/portal/notification-preferences", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Preference>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Preference>>> {
    let mut categories = vec!["news"];
    if has(current.id, ENROLLMENT_WRITE).await? {
        categories.push("digest");
    }
    let mut out = vec![];
    for category in categories {
        let enabled =
            crate::actions::data::notification_preferences::enabled(current.person_id, category)
                .await?;
        out.push(Preference {
            category: category.into(),
            enabled: enabled.unwrap_or(true),
        });
    }
    Ok(Json(out))
}
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PreferenceInput {
    pub category: String,
    pub enabled: bool,
}

/// Accende o spegne una categoria facoltativa per chi accede. Basta l'accesso.
#[utoipa::path(put, path = "/portal/notification-preferences", tag = "portal", request_body = PreferenceInput,
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(p): Valid<PreferenceInput>,
) -> laravel::Result<NoContent> {
    set(current.person_id, &p.category, p.enabled).await?;
    Ok(NoContent)
}
