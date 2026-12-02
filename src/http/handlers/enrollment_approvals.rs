//! Approvazione di un'iscrizione in attesa di approvazione.

use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};

use laravel::model::update;

use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, EnrollmentPolicy};

/// Approva un'iscrizione in attesa di approvazione. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/approval", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Approvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let pending = models::Enrollment::query()
        .filter(models::Enrollment::id.eq(id) & models::Enrollment::status.eq("pending_approval"));
    let done = update!(pending {
        status: "active",
        activated_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
