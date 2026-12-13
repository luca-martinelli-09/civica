//! I campi personalizzati di un rapporto.

use laravel::db;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Request};
use serde_json::{Map, Value};

use crate::actions::custom_fields;
use crate::actions::relationships::ENTITY;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, PersonRelationshipPolicy};

/// Cambia i campi personalizzati di un rapporto (`null` toglie un valore). Permesso `person.write`.
#[utoipa::path(put, path = "/person-relationships/{person_relationship}/custom", tag = "persons", params(("person_relationship" = Uuid, Path)),
    request_body = Object, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    relationship: models::PersonRelationship,
    request: Request,
) -> laravel::Result<NoContent> {
    crate::http::require_json(request.header("content-type"))?;
    let values: Map<String, Value> = request.json()?;
    current
        .authorize(PersonRelationshipPolicy::update, ())
        .await?;
    let custom = Value::Object(custom_fields::checked(&current, ENTITY, &values).await?);
    models::PersonRelationship::query()
        .filter(models::PersonRelationship::id.eq(relationship.id))
        .update_values(db::values! { custom: db::raw!("jsonb_strip_nulls(custom || {custom})") })
        .await?;
    Ok(NoContent)
}
