//! La firma di chi accede, come tutore, su un documento emesso a un minore che segue.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::enrollments::SignatureInput;
use crate::actions::portal::visible;
use crate::actions::signatures::record;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalSignatureInput {
    /// Chi firma dichiara che l'altro tutore è d'accordo.
    #[serde(default)]
    pub declaration: bool,
}

/// Chi accede firma come tutore un documento emesso a un minore della famiglia. Basta l'accesso.
#[utoipa::path(post, path = "/portal/issued-documents/{issued_document}/signatures", tag = "portal",
    params(("issued_document" = Uuid, Path)), request_body = PortalSignatureInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<PortalSignatureInput>,
) -> laravel::Result<NoContent> {
    let ward = crate::actions::data::issued_document_signatures::ward(id)
        .await?
        .ok_or(AppError::NotFound)?;
    // un documento fuori dalla famiglia è come se non esistesse
    visible(current.person_id, ward).await?;
    let sig = SignatureInput {
        guardian_id: current.person_id,
        declaration: input.declaration,
    };
    record("issued_document", id, ward, &sig, "online").await?;
    Ok(NoContent)
}
