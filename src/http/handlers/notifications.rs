//! Il centro notifiche: rimostra nell'app le comunicazioni ricevute da chi accede, senza quelle
//! d'accesso.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::notifications as data;
use crate::actions::notifications::excerpt;
use crate::auth::CurrentAccount;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Notification {
    pub id: Uuid,
    pub template: String,
    pub subject: String,
    /// Il testo, accorciato.
    pub excerpt: String,
    /// Il testo intero, per leggerlo tutto nell'app; vuoto se non si compone più.
    pub body: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub queued_at: DateTime<Utc>,
    pub unread: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NotificationCenter {
    pub unread: i64,
    pub items: Vec<Notification>,
}

/// Le ultime 30 comunicazioni ricevute da chi accede, con quante sono nuove. Restano fuori quelle
/// d'accesso (con un link segreto, che vale solo nell'email) e quelle non partite. Basta l'accesso.
#[utoipa::path(get, path = "/notifications", tag = "portal", security(("session" = [])),
    responses((status = 200, body = NotificationCenter)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<NotificationCenter>> {
    let rows = data::recent(current.person_id, current.id).await?;
    let unread = data::unread(current.person_id, current.id).await?;
    let items = rows
        .into_iter()
        .map(|(id, template, locale, mut payload, queued_at, unread)| {
            // il link per disiscriversi e quello segreto (tolto dopo l'invio) restano nell'email
            payload["secret_unsubscribe"] = serde_json::json!("");
            if payload.get("secret_link").is_none() {
                payload["secret_link"] = serde_json::json!("");
            }
            let (subject, body) = crate::messages::render(&template, &locale, &payload);
            let excerpt = excerpt(&template, &body);
            let body = if excerpt.is_empty() {
                String::new()
            } else {
                body.trim().to_string()
            };
            Notification {
                id,
                template,
                subject,
                excerpt,
                body,
                queued_at,
                unread,
            }
        })
        .collect();
    Ok(Json(NotificationCenter { unread, items }))
}
