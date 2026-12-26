//! Le consegne di prova di un webhook, inviate subito.

use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::WebhookPolicy;

/// Una consegna di prova, subito. Permesso `webhook.manage`.
#[utoipa::path(post, path = "/webhooks/{webhook}/tests", tag = "webhooks", params(("webhook" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = Saved), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(WebhookPolicy::manage, ()).await?;
    // una prova alla volta: ognuna può tenere occupata la coda di tutti fino allo scadere dell'attesa
    let waiting = laravel::db::table("webhook_delivery")
        .filter(laravel::db::col("subscription_id").eq(id))
        .filter(laravel::db::col("event_type").eq("webhook.test"))
        .filter(laravel::db::col("status").eq("pending"))
        .exists()
        .await?;
    if waiting {
        return Err(AppError::RateLimited.into());
    }
    let delivery = crate::actions::data::webhooks::test_delivery(id)
        .await?
        .ok_or(AppError::NotFound)?;
    crate::actions::data::webhooks::enqueue(delivery).await?;
    Ok(Created(Saved { id: delivery }))
}
