//! Gli avvisi per email della segreteria.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Inject;
use uuid::Uuid;

use crate::AppState;
use crate::actions::announcements::{Announcement, history, send};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::permissions::COMMUNICATION_SEND;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AnnouncementInput {
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(required, max_length(10000))]
    pub body: String,
    /// `all`, `section`, `offer`, `group`.
    pub audience_kind: String,
    /// La sezione, l'attività o il gruppo; assente per `all`.
    pub audience_id: Option<Uuid>,
}

/// Lo storico degli avvisi. Permesso `communication.send`.
#[utoipa::path(get, path = "/announcements", tag = "communications", security(("session" = [])),
    responses((status = 200, body = Vec<Announcement>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Announcement>>> {
    current.require(COMMUNICATION_SEND).await?;
    Ok(Json(history(&current.tenant.default_locale).await?))
}

/// Invia un avviso: un'email per indirizzo, dalla coda. Permesso `communication.send`.
#[utoipa::path(post, path = "/announcements", tag = "communications", request_body = AnnouncementInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`announcement.invalid` (con `detail`)")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Valid(a): Valid<AnnouncementInput>,
) -> laravel::Result<Created<Saved>> {
    current.require(COMMUNICATION_SEND).await?;
    let (title, body) = (a.title.trim(), a.body.trim());
    if title.is_empty() || body.is_empty() {
        return Err(AppError::AnnouncementInvalid("oggetto e testo".into()).into());
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let id = send(
        &current,
        &origin,
        title,
        body,
        &a.audience_kind,
        a.audience_id,
    )
    .await?;
    Ok(Created(Saved { id }))
}
