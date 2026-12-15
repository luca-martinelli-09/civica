//! Gli avvisi arrivati a chi accede e ai minori di cui è tutore.

use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::announcements::received;
use crate::auth::CurrentAccount;
use chrono::{DateTime, Utc};

/// Un avviso come lo vede la famiglia.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalAnnouncement {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    /// La sezione, l'attività o il gruppo a cui era rivolto; assente per tutti.
    pub audience_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Gli ultimi avvisi della famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/announcements", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<PortalAnnouncement>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PortalAnnouncement>>> {
    let family = crate::actions::portal::family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let rows = received(&current.tenant.default_locale, family).await?;
    Ok(Json(
        rows.into_iter()
            .map(|a| PortalAnnouncement {
                id: a.id,
                title: a.title,
                body: a.body,
                audience_name: a.audience_name,
                created_at: a.created_at,
            })
            .collect(),
    ))
}
