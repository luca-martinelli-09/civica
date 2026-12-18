//! Archivio delle persone: una scheda archiviata esce dall'elenco dell'anagrafica ma resta com'è
//! (soci, pagamenti, storico) e si ripristina quando serve.

use laravel::http::NoContent;
use laravel::model::update;
use serde_json::json;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::events;
use crate::models::Person;
use crate::permissions::PERSON_WRITE;

/// Archivia la persona; se lo è già non cambia nulla. Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{person}/archive", tag = "persons", params(("person" = uuid::Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Archiviata"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(current: CurrentAccount, mut person: Person) -> laravel::Result<NoContent> {
    current.require(PERSON_WRITE).await?;
    if person.archived_at.is_none() {
        update!(person {
            archived_at: laravel::now().timestamp(),
        })
        .await?;
        events::emit("person.updated", "person", person.id, json!({})).await?;
    }
    Ok(NoContent)
}

/// Rimette la persona nell'elenco dell'anagrafica. Permesso `person.write`.
#[utoipa::path(delete, path = "/persons/{person}/archive", tag = "persons", params(("person" = uuid::Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(current: CurrentAccount, mut person: Person) -> laravel::Result<NoContent> {
    current.require(PERSON_WRITE).await?;
    if person.archived_at.is_some() {
        update!(person {
            archived_at: None::<laravel::time::Timestamp>,
        })
        .await?;
        events::emit("person.updated", "person", person.id, json!({})).await?;
    }
    Ok(NoContent)
}
