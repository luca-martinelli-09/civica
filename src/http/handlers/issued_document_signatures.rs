//! La firma di un tutore su un documento emesso a un minore, dal back-office.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::enrollments::SignatureInput;
use crate::actions::signatures::record;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PERSON_WRITE;

/// Firma di un tutore su un documento emesso a un minore. Permesso `person.write`.
#[utoipa::path(post, path = "/issued-documents/{issued_document}/signatures", tag = "documents",
    params(("issued_document" = Uuid, Path)), request_body = SignatureInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(sig): Valid<SignatureInput>,
) -> laravel::Result<NoContent> {
    current.require(PERSON_WRITE).await?;
    let ward: Uuid = db::table("issued_document")
        .filter(col("id").eq(id) & col("person_id").is_not_null())
        .value("person_id")
        .await?
        .ok_or(AppError::NotFound)?;
    record("issued_document", id, ward, &sig, "desk").await?;
    Ok(NoContent)
}
