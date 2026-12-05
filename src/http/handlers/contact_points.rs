//! Punti di contatto di persone e organizzazioni: più recapiti per ciascuno, tipo per tipo.

use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::contacts::clean_value;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::person_relations::{RelationSaved, trim};
use crate::models::{self, ContactPolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct ContactPoint {
    pub id: Uuid,
    /// `email`, `phone`, `pec`, `website`, `social` o `other`.
    pub kind: String,
    pub value: String,
    pub label: Option<String>,
    pub position: i32,
}

impl From<models::ContactPoint> for ContactPoint {
    fn from(c: models::ContactPoint) -> Self {
        Self {
            id: c.id,
            kind: c.kind,
            value: c.value,
            label: c.label,
            position: c.position,
        }
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ContactPointInput {
    /// Il titolare: una persona oppure un'organizzazione, non entrambe. Ignorato in modifica.
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub kind: String,
    pub value: String,
    pub label: Option<String>,
}

async fn list(owner: &'static str, id: Uuid) -> laravel::Result<Json<Vec<ContactPoint>>> {
    let rows = models::ContactPoint::query()
        .filter(laravel::db::col(owner).eq(id))
        .order_by("position")
        .order_by("kind")
        .order_by("value")
        .get()
        .await?;
    Ok(Json(rows.into_iter().map(ContactPoint::from).collect()))
}

/// Recapiti di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/contact-points", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<ContactPoint>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn person_index(
    current: CurrentAccount,
    person: models::Person,
) -> laravel::Result<Json<Vec<ContactPoint>>> {
    current.authorize(ContactPolicy::view_any, ()).await?;
    list("person_id", person.id).await
}

/// Recapiti di un'organizzazione. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/contact-points", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<ContactPoint>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn organization_index(
    current: CurrentAccount,
    organization: models::Organization,
) -> laravel::Result<Json<Vec<ContactPoint>>> {
    current.authorize(ContactPolicy::view_any, ()).await?;
    list("organization_id", organization.id).await
}

/// Nuovo recapito. Permesso `person.write`.
#[utoipa::path(post, path = "/contact-points", tag = "persons", request_body = ContactPointInput,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved),
              (status = 400, body = ErrorBody, description = "`contact.email_invalid`, `contact.phone_invalid`, `contact.url_invalid`, `contact.kind_invalid`, `contact.owner_invalid`, `contact.value_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<ContactPointInput>,
) -> laravel::Result<Created<RelationSaved>> {
    current.authorize(ContactPolicy::write, ()).await?;
    let value = clean_value(&c.kind, &c.value)?;
    // il titolare si legge con la portata dell'account: una persona fuori vista è un 404
    match (c.person_id, c.organization_id) {
        (Some(p), None) => {
            models::Person::find_or_fail(p).await?;
        }
        (None, Some(o)) => {
            models::Organization::find_or_fail(o).await?;
        }
        _ => return Err(AppError::ContactOwnerInvalid.into()),
    }
    let id = create!(models::ContactPoint {
        person_id: c.person_id,
        organization_id: c.organization_id,
        kind: c.kind,
        value,
        label: trim(c.label),
    })
    .await?
    .id;
    Ok(Created(RelationSaved { id }))
}

/// Modifica un recapito. Permesso `person.write`.
#[utoipa::path(put, path = "/contact-points/{contact_point}", tag = "persons", params(("contact_point" = Uuid, Path)),
    request_body = ContactPointInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`contact.email_invalid`, `contact.phone_invalid`, `contact.url_invalid`, `contact.kind_invalid`, `contact.value_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut contact_point: models::ContactPoint,
    Valid(c): Valid<ContactPointInput>,
) -> laravel::Result<NoContent> {
    current.authorize(ContactPolicy::write, ()).await?;
    let value = clean_value(&c.kind, &c.value)?;
    update!(contact_point {
        kind: c.kind,
        value: value,
        label: trim(c.label),
    })
    .await?;
    Ok(NoContent)
}

/// Toglie un recapito. Permesso `person.write`.
#[utoipa::path(delete, path = "/contact-points/{contact_point}", tag = "persons", params(("contact_point" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(ContactPolicy::write, ()).await?;
    models::ContactPoint::find_or_fail(id)
        .await?
        .delete()
        .await?;
    Ok(NoContent)
}
