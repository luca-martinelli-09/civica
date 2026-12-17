//! Gli avvisi per chi accede e per i minori di cui è tutore: arrivati per email o solo nell'area
//! riservata.

use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::announcements::received;
use crate::actions::notifications::shorten;
use crate::auth::CurrentAccount;
use crate::rich_text;
use chrono::{DateTime, NaiveDate, Utc};

/// Un avviso come lo vede la famiglia.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalAnnouncement {
    pub id: Uuid,
    pub title: String,
    /// In HTML sicuro.
    pub body: String,
    /// L'inizio del testo su una riga, senza formato: per la home.
    pub excerpt: String,
    /// La sezione, l'attività o il gruppo a cui era rivolto; assente per tutti.
    pub audience_name: Option<String>,
    pub created_at: DateTime<Utc>,
    /// Arrivato anche per email; `false`: solo qui, nel suo periodo.
    pub send_email: bool,
    pub visible_from: Option<NaiveDate>,
    pub visible_until: Option<NaiveDate>,
    /// In primo piano oggi: va nella home.
    pub featured: bool,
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
            .map(|a| {
                let body = rich_text::html(&a.body);
                PortalAnnouncement {
                    id: a.id,
                    title: a.title,
                    excerpt: shorten(&rich_text::plain(&body)),
                    body,
                    audience_name: a.audience_name,
                    created_at: a.created_at,
                    send_email: a.send_email,
                    visible_from: a.visible_from,
                    visible_until: a.visible_until,
                    featured: a.featured,
                }
            })
            .collect(),
    ))
}
