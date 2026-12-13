//! Le firme dei tutori su una domanda di ammissione di un minore.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::enrollments::SignatureInput;
use crate::actions::signatures::{self, DocumentSignatures};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_applications::{collected, pending};
use crate::permissions::PERSON_WRITE;

/// Firma di un tutore su una domanda in attesa di un minore; restituisce le firme raccolte.
/// Permesso `person.write`.
#[utoipa::path(post, path = "/membership-applications/{membership_application}/signatures", tag = "members",
    params(("membership_application" = Uuid, Path)), request_body = SignatureInput, security(("session" = [])),
    responses((status = 200, body = DocumentSignatures),
              (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`: non è un tutore che può firmare"),
              (status = 404, body = ErrorBody, description = "`not_found`: domanda inesistente, già decisa o di un ente")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(sig): Valid<SignatureInput>,
) -> laravel::Result<Json<DocumentSignatures>> {
    current.require(PERSON_WRITE).await?;
    let (application, type_id, _) = pending(id).await?;
    let ward = application.person_id.ok_or(AppError::NotFound)?;
    signatures::record("membership_application", id, ward, &sig, "desk").await?;
    Ok(Json(collected(id, ward, type_id).await?))
}
