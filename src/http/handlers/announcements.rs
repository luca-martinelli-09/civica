//! Gli avvisi della segreteria, per email o solo nell'area riservata.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::announcements::{self, Announcement, AnnouncementInput, history, send};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::permissions::COMMUNICATION_SEND;

/// Lo storico degli avvisi. Permesso `communication.send`.
#[utoipa::path(get, path = "/announcements", tag = "communications", security(("session" = [])),
    responses((status = 200, body = Vec<Announcement>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Announcement>>> {
    current.require(COMMUNICATION_SEND).await?;
    Ok(Json(history(&current.tenant.default_locale).await?))
}

/// Un avviso. Permesso `communication.send`.
#[utoipa::path(get, path = "/announcements/{announcement}", tag = "communications", params(("announcement" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Announcement), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Announcement>> {
    current.require(COMMUNICATION_SEND).await?;
    let found = announcements::find(&current.tenant.default_locale, id).await?;
    Ok(Json(found.ok_or(AppError::NotFound)?))
}

/// Invia un avviso (un'email per indirizzo, dalla coda) o, con `send_email` falso, lo pubblica solo
/// nell'area riservata. Permesso `communication.send`.
#[utoipa::path(post, path = "/announcements", tag = "communications", request_body = AnnouncementInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`announcement.invalid` (con `detail`)")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Valid(a): Valid<AnnouncementInput>,
) -> laravel::Result<Created<Saved>> {
    current.require(COMMUNICATION_SEND).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let id = send(&current, &origin, a).await?;
    Ok(Created(Saved { id }))
}

/// Modifica un avviso: tutto se è solo nell'area riservata, periodo e primo piano se è già partito
/// per email. Permesso `communication.send`.
#[utoipa::path(put, path = "/announcements/{announcement}", tag = "communications", params(("announcement" = Uuid, Path)),
    request_body = AnnouncementInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 400, body = ErrorBody, description = "`announcement.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(a): Valid<AnnouncementInput>,
) -> laravel::Result<NoContent> {
    current.require(COMMUNICATION_SEND).await?;
    announcements::update(&current.tenant.default_locale, id, a).await?;
    Ok(NoContent)
}

/// Elimina un avviso solo per l'area riservata; quelli per email restano nello storico. Permesso
/// `communication.send`.
#[utoipa::path(delete, path = "/announcements/{announcement}", tag = "communications", params(("announcement" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Eliminato"), (status = 400, body = ErrorBody, description = "`announcement.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(COMMUNICATION_SEND).await?;
    announcements::delete(&current.tenant.default_locale, id).await?;
    Ok(NoContent)
}
