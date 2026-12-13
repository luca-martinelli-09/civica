//! Il recapito principale di una persona della famiglia dal portale: un'email o un telefono degli
//! altri recapiti prende il posto di quello della scheda.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::portal_contact_points::owned;
use crate::models;

/// Rende principale un'email o un telefono: prende il posto di quello della scheda, che resta fra
/// gli altri recapiti.
#[utoipa::path(post, path = "/portal/people/{person}/contact-points/{contact_point}/primary", tag = "portal",
    params(("person" = Uuid, Path), ("contact_point" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Fatto"),
              (status = 400, body = ErrorBody, description = "`contact.kind_invalid` (solo email e telefono)"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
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
