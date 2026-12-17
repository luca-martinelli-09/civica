//! Il centro notifiche: rimostra nell'app le comunicazioni ricevute da chi accede, senza quelle
//! d'accesso.

use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;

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
    /// Il testo di un avviso col suo formato, in HTML sicuro; assente per le altre comunicazioni.
    pub html: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub queued_at: DateTime<Utc>,
    pub unread: bool,
    /// Il PDF allegato all'email (fattura, nota di credito, preventivo), da scaricare di nuovo.
    pub attachment: Option<NotificationAttachment>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NotificationAttachment {
    /// Il nome del file, com'era nell'email.
    pub name: String,
    /// Dove scaricarlo (`/api/notifications/{id}/attachment`).
    pub url: String,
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
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
) -> laravel::Result<Json<NotificationCenter>> {
    let rows = data::recent(current.person_id, current.id).await?;
    let unread = data::unread(current.person_id, current.id).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let items = rows
        .into_iter()
        .map(
            |(id, template, locale, mut payload, queued_at, unread, source_type, source_id)| {
                // il link per disiscriversi resta nell'email; quello segreto (tolto dopo l'invio) diventa
                // la pagina dell'area riservata che fa la stessa cosa, se c'è
                payload["secret_unsubscribe"] = serde_json::json!("");
                if payload.get("secret_link").is_none() {
                    let page = portal_page(&template, source_type.as_deref(), source_id)
                        .map(|path| format!("{origin}{path}"));
                    payload["secret_link"] = serde_json::json!(page.unwrap_or_default());
                }
                let attachment = (template == "document-email"
                    && matches!(source_type.as_deref(), Some("fiscal_document" | "estimate"))
                    && source_id.is_some())
                .then(|| NotificationAttachment {
                    name: payload[crate::delivery::ATTACHMENT_NAME]
                        .as_str()
                        .unwrap_or("documento.pdf")
                        .to_owned(),
                    url: format!("/api/notifications/{id}/attachment"),
                });
                let (subject, body) = crate::messages::render(&template, &locale, &payload);
                let excerpt = excerpt(&template, &body);
                let body = if excerpt.is_empty() {
                    String::new()
                } else {
                    body.trim().to_string()
                };
                let html = payload["body_html"].as_str().map(crate::rich_text::html);
                Notification {
                    id,
                    template,
                    subject,
                    excerpt,
                    body,
                    html,
                    queued_at,
                    unread,
                    attachment,
                }
            },
        )
        .collect();
    Ok(Json(NotificationCenter { unread, items }))
}

/// La pagina dell'area riservata che sostituisce il link dell'email, che valeva solo lì: la
/// prenotazione (vederla, pagarla, annullarla, prendere il posto liberato) o i pagamenti.
fn portal_page(
    template: &str,
    source_type: Option<&str>,
    source_id: Option<Uuid>,
) -> Option<String> {
    match (template, source_type, source_id) {
        (
            "booking" | "booking-moved" | "booking-place-free" | "payment-link",
            Some("booking"),
            Some(id),
        ) => Some(format!("/portale/prenotazioni/{id}")),
        ("payment-link", _, _) => Some("/portale/pagamenti".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagina_al_posto_del_link() {
        let id = Uuid::nil();
        assert_eq!(
            portal_page("booking", Some("booking"), Some(id)).as_deref(),
            Some("/portale/prenotazioni/00000000-0000-0000-0000-000000000000")
        );
        assert_eq!(
            portal_page("payment-link", None, None).as_deref(),
            Some("/portale/pagamenti")
        );
        assert_eq!(portal_page("booking", None, None), None);
        assert_eq!(
            portal_page("installment-due", Some("booking"), Some(id)),
            None
        );
    }
}
