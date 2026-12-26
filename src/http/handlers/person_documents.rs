//! Documenti a scadenza di una persona, col semaforo.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;

use crate::actions::documents::{
    Audience, DocumentInput, DocumentSaved, PersonDocument, insert, list,
};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{Person, PersonDocumentPolicy};

/// Documenti di una persona, i più recenti per primi. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/documents", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonDocument>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<PersonDocument>>> {
    let person = person.id;
    current
        .authorize(PersonDocumentPolicy::view_any, ())
        .await?;
    let health =
        crate::permissions::has_over(current.id, crate::permissions::HEALTH_DATA_READ, person)
            .await?;
    let rows = list(
        person,
        &current.tenant.default_locale,
        Audience::Staff { health },
    )
    .await?;
    Ok(Json(rows))
}

/// Registra un documento della persona. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/documents", tag = "persons", params(("person" = Uuid, Path)),
    request_body = DocumentInput, security(("session" = [])),
    responses((status = 201, body = DocumentSaved),
              (status = 400, body = ErrorBody, description = "`document.expiry_required`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    person: Person,
    Valid(d): Valid<DocumentInput>,
) -> laravel::Result<Created<DocumentSaved>> {
    current.authorize(PersonDocumentPolicy::create, ()).await?;
    let id = insert(person.id, &d, current.id).await?;
    Ok(Created(DocumentSaved { id }))
}
