//! Firme dei tutori su un'iscrizione.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};

use serde::Serialize;
use uuid::Uuid;

use crate::actions::enrollments::{SignatureInput, settle};
use crate::actions::signatures;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, EnrollmentPolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct SignOutcome {
    /// Stato dell'iscrizione dopo la firma.
    pub status: String,
}

/// Registra la firma di un tutore su un'iscrizione e ne ricalcola lo stato: con l'ultima firma
/// che serve, l'iscrizione esce da "manca una firma". Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/signatures", tag = "offers", params(("enrollment" = Uuid, Path)),
    request_body = SignatureInput, security(("session" = [])),
    responses((status = 200, body = SignOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`: non è un tutore che può firmare"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(sig): Valid<SignatureInput>,
) -> laravel::Result<Json<SignOutcome>> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let enrollment = models::Enrollment::query()
        .filter(models::Enrollment::id.eq(id) & models::Enrollment::is_open())
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (ward, status) = (enrollment.person_id, enrollment.status);
    signatures::record("enrollment", id, ward, &sig, "desk").await?;
    let status = if status == "pending_signature" {
        settle(&current, id).await?
    } else {
        status
    };
    Ok(Json(SignOutcome { status }))
}
