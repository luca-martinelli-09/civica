//! Le preferenze delle notifiche di chi accede: le categorie facoltative (il riepilogo serale).

use laravel::http::{Json, NoContent};
use laravel::prelude::Valid;
use serde::Serialize;

use laravel::db::{self, col};

use crate::actions::notifications::set;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::{ENROLLMENT_WRITE, has};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Preference {
    /// `digest` (riepilogo serale per chi gestisce le iscrizioni).
    pub category: String,
    pub enabled: bool,
}

/// Le preferenze di chi accede: le categorie facoltative che lo riguardano. Basta l'accesso.
#[utoipa::path(get, path = "/portal/notification-preferences", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Preference>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Preference>>> {
    let mut categories = vec![];
    if has(current.id, ENROLLMENT_WRITE).await? {
        categories.push("digest");
    }
    let mut out = vec![];
    for category in categories {
        let enabled: Option<bool> = db::table("notification_preference")
            .filter(col("person_id").eq(current.person_id) & col("category").eq(category))
            .value("enabled")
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
