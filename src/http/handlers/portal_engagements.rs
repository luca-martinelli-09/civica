//! Gli incarichi di chi accede, con la presa visione della lettera d'incarico.

use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use uuid::Uuid;

use laravel::model::update;

use crate::actions::staff::Engagement;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::Engagement as Assigned;

/// Gli incarichi di chi accede, con la lettera da leggere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/engagements", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Engagement>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Engagement>>> {
    let rows = crate::actions::data::portal_engagements::current_of(
        &current.tenant.default_locale,
        current.person_id,
    )
    .await?;
    Ok(Json(rows))
}

/// Presa visione della lettera d'incarico, dal portale di chi ha l'incarico. Basta l'accesso.
#[utoipa::path(post, path = "/portal/engagements/{engagement}/acknowledge", tag = "portal", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn acknowledge(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let done = update!(Assigned::query()
        .filter(Assigned::id.eq(id) & Assigned::person_id.eq(current.person_id))
        .filter(Assigned::letter_document_id.is_not_null() & Assigned::letter_acknowledged_at.is_null()) {
        letter_acknowledged_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
