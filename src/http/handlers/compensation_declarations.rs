//! Compensi di lavoro sportivo ricevuti da altri enti, dichiarati dal collaboratore.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::StaffPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DeclarationInput {
    pub year: i16,
    pub other_entities_cents: i64,
}

/// Il collaboratore dichiara i compensi di lavoro sportivo ricevuti da altri enti nell'anno.
/// Lo staff o la persona stessa.
#[utoipa::path(put, path = "/persons/{person}/compensation-declaration", tag = "staff", params(("person" = Uuid, Path)),
    request_body = DeclarationInput, security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(d): Valid<DeclarationInput>,
) -> laravel::Result<NoContent> {
    if d.other_entities_cents < 0 || !(2000..=2100).contains(&d.year) {
        return Err(AppError::StaffInvalid("anno e importo".into()).into());
    }
    current.authorize(StaffPolicy::edit_person, &person).await?;
    crate::actions::data::compensation_declarations::declare(
        person,
        d.year,
        d.other_entities_cents,
    )
    .await?;
    Ok(NoContent)
}
