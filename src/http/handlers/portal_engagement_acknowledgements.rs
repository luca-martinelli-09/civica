//! La presa visione della lettera d'incarico, dal portale di chi ha l'incarico.

use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use laravel::model::update;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::Engagement as Assigned;

/// Presa visione della lettera d'incarico, dal portale di chi ha l'incarico. Basta l'accesso.
#[utoipa::path(post, path = "/portal/engagements/{engagement}/acknowledgement", tag = "portal", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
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
