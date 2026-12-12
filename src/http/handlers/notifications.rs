//! Il centro notifiche: rimostra nell'app le comunicazioni ricevute da chi accede, senza quelle
//! d'accesso.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::notifications::{PRIVATE_TEMPLATES, excerpt};
use crate::auth::CurrentAccount;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Notification {
    pub id: Uuid,
    pub template: String,
    pub subject: String,
    /// Il testo, accorciato.
    pub excerpt: String,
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
    let filter = format!(
        "m.person_id = $1 and m.channel = 'email' and m.status in ('queued', 'sent')
         and m.template not like 'auth-%' and m.template <> all('{{{}}}')
         and not exists (select 1 from jsonb_object_keys(m.payload) k
                         where starts_with(k, '{}') and k <> 'secret_unsubscribe')",
        PRIVATE_TEMPLATES.join(","),
        crate::messages::SECRET_PREFIX
    );
    // SQL: le chiavi del payload (`jsonb_object_keys`) e la lettura dell'account, date del contratto
    let rows: Vec<(Uuid, String, String, serde_json::Value, DateTime<Utc>, bool)> =
        crate::sql::query_built(&format!(
            "select m.id, m.template, m.locale, m.payload, m.queued_at at time zone 'UTC',
                    m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')
             from message m where {filter} order by m.queued_at desc limit 30"
        ))
        .bind(current.person_id)
        .bind(current.id).all()
        .await?;
    // SQL: lo stesso filtro, contato
    let unread: i64 = crate::sql::query_built(&format!(
        "select count(*) from message m where {filter}
           and m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')"
    ))
    .bind(current.person_id)
    .bind(current.id).scalar_one()
    .await?;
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
            Notification {
                id,
                template,
                subject,
                excerpt,
                queued_at,
                unread,
            }
        })
        .collect();
    Ok(Json(NotificationCenter { unread, items }))
}

/// Segna come viste tutte le comunicazioni ricevute fin qui. Basta l'accesso.
#[utoipa::path(post, path = "/notifications/seen", tag = "portal", security(("session" = [])),
    responses((status = 204)))]
pub async fn mark_seen(current: CurrentAccount) -> laravel::Result<NoContent> {
    // l'ora del database, la stessa di `queued_at` con cui si confronta
    db::table("account")
        .filter(col("id").eq(current.id))
        .update(values! { notifications_seen_at: db::raw!("now()") })
        .await?;
    Ok(NoContent)
}
