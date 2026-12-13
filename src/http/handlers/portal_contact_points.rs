//! Gli altri recapiti di una persona della famiglia dal portale, per sé e per i figli che si possono
//! iscrivere: aggiungere, cambiare, togliere e rendere principale un'email o un telefono.

use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::contacts::clean_value;
use crate::actions::portal::editable;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::person_relations::{RelationSaved, trim};
use crate::models;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalContactPointInput {
    /// `email`, `phone`, `pec`, `website`, `social` o `other`.
    pub kind: String,
    pub value: String,
    pub label: Option<String>,
}

/// Il recapito, se è della persona e chi accede ne può cambiare i dati; altrimenti non esiste.
async fn owned(me: Uuid, person: Uuid, id: Uuid) -> Result<models::ContactPoint, AppError> {
    editable(me, person).await?;
    models::ContactPoint::find(id)
        .await?
        .filter(|c| c.person_id == Some(person))
        .ok_or(AppError::NotFound)
}

/// Un nuovo recapito per sé o per un figlio.
#[utoipa::path(post, path = "/portal/people/{person}/contact-points", tag = "portal", params(("person" = Uuid, Path)),
    request_body = PortalContactPointInput, security(("session" = [])),
    responses((status = 201, body = RelationSaved),
              (status = 400, body = ErrorBody, description = "`contact.email_invalid`, `contact.phone_invalid`, `contact.url_invalid`, `contact.kind_invalid`, `contact.value_required`"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(c): Valid<PortalContactPointInput>,
) -> laravel::Result<Created<RelationSaved>> {
    editable(current.person_id, person).await?;
    let value = clean_value(&c.kind, &c.value)?;
    let id = create!(models::ContactPoint {
        person_id: Some(person),
        kind: c.kind,
        value,
        label: trim(c.label),
    })
    .await?
    .id;
    Ok(Created(RelationSaved { id }))
}

/// Cambia un recapito.
#[utoipa::path(put, path = "/portal/people/{person}/contact-points/{contact_point}", tag = "portal",
    params(("person" = Uuid, Path), ("contact_point" = Uuid, Path)),
    request_body = PortalContactPointInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`contact.email_invalid`, `contact.phone_invalid`, `contact.url_invalid`, `contact.kind_invalid`, `contact.value_required`"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params((person, id)): Params<(Uuid, Uuid)>,
    Valid(c): Valid<PortalContactPointInput>,
) -> laravel::Result<NoContent> {
    let mut point = owned(current.person_id, person, id).await?;
    let value = clean_value(&c.kind, &c.value)?;
    update!(point {
        kind: c.kind,
        value: value,
        label: trim(c.label),
    })
    .await?;
    Ok(NoContent)
}

/// Toglie un recapito.
#[utoipa::path(delete, path = "/portal/people/{person}/contact-points/{contact_point}", tag = "portal",
    params(("person" = Uuid, Path), ("contact_point" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Tolto"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params((person, id)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    owned(current.person_id, person, id).await?.delete().await?;
    Ok(NoContent)
}

/// Rende principale un'email o un telefono: prende il posto di quello della scheda, che resta fra
/// gli altri recapiti.
#[utoipa::path(post, path = "/portal/people/{person}/contact-points/{contact_point}/primary", tag = "portal",
    params(("person" = Uuid, Path), ("contact_point" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Fatto"),
              (status = 400, body = ErrorBody, description = "`contact.kind_invalid` (solo email e telefono)"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`"),
              (status = 404, body = ErrorBody)))]
pub async fn primary(
    current: CurrentAccount,
    Params((person, id)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    let mut point = owned(current.person_id, person, id).await?;
    let mut p = models::Person::find_or_fail(person).await?;
    let old = match point.kind.as_str() {
        "email" => {
            let old = p.email.clone();
            update!(p {
                email: Some(point.value.clone())
            })
            .await?;
            old
        }
        "phone" => {
            let old = p.phone.clone();
            update!(p {
                phone: Some(point.value.clone())
            })
            .await?;
            old
        }
        _ => return Err(AppError::ContactKindInvalid.into()),
    };
    match old {
        Some(old) => update!(point { value: old }).await?,
        None => point.delete().await?,
    }
    Ok(NoContent)
}
