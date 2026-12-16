//! Tipi di relazione configurabili: una delega al ritiro di un minore, un familiare, il referente
//! di un'azienda o di un Comune.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::person_relations::RelationSaved;
use crate::models::{self, RelationTarget, RelationTypePolicy};

pub use crate::actions::data::relation_types::RelationType;

/// Tipi di relazione dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/relation-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<RelationType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RelationType>>> {
    current.authorize(RelationTypePolicy::view_any, ()).await?;
    let rows = crate::actions::data::relation_types::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RelationTypeInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    pub target: RelationTarget,
    /// Chi sta dal lato di partenza; se manca, una persona.
    pub source: Option<RelationTarget>,
    #[serde(default)]
    pub requires_document: bool,
    pub active: bool,
}

fn code_taken(e: laravel::Error) -> AppError {
    match laravel::db::is_unique_violation(&e) {
        true => AppError::CodeTaken,
        false => e.into(),
    }
}

/// Codice e lato di partenza, controllati.
fn check(t: &RelationTypeInput) -> Result<(String, RelationTarget), AppError> {
    let code = t.code.trim().to_lowercase();
    let ok = code
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    let source = t.source.unwrap_or(RelationTarget::Person);
    if source == RelationTarget::Organization && t.target == RelationTarget::Person {
        return Err(AppError::RelationSourceInvalid);
    }
    Ok((code, source))
}

/// Nuovo tipo di relazione. Permesso `structure.manage`.
#[utoipa::path(post, path = "/relation-types", tag = "persons", request_body = RelationTypeInput,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `relation.source_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<RelationTypeInput>,
) -> laravel::Result<Created<RelationSaved>> {
    let (code, source) = check(&t)?;
    current.authorize(RelationTypePolicy::create, ()).await?;
    let id = create!(models::RelationType {
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): t.name.trim() }),
        target: t.target,
        source,
        requires_document: t.requires_document,
        active: t.active,
    })
    .await
    .map_err(code_taken)?
    .id;
    Ok(Created(RelationSaved { id }))
}

/// Elimina un tipo che nessuna relazione usa. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/relation-types/{relation_type}", tag = "persons", params(("relation_type" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`relation_type.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(RelationTypePolicy::create, ()).await?;
    removals::remove("relation_type", id, "relation_type.in_use").await?;
    Ok(NoContent)
}

/// Modifica un tipo di relazione; i due lati si cambiano finché nessuna relazione lo usa. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/relation-types/{relation_type}", tag = "persons", params(("relation_type" = Uuid, Path)),
    request_body = RelationTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`, `relation_type.in_use`")))]
pub async fn update(
    current: CurrentAccount,
    mut kind: models::RelationType,
    Valid(t): Valid<RelationTypeInput>,
) -> laravel::Result<NoContent> {
    let (code, source) = check(&t)?;
    current.authorize(RelationTypePolicy::create, ()).await?;
    if (kind.source, kind.target) != (source, t.target) {
        for table in ["person_relation", "organization_relation"] {
            removals::refuse_if_linked(table, "relation_type_id", kind.id, "relation_type.in_use")
                .await?;
        }
    }
    let mut name_i18n = kind.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), t.name.trim().into());
    }
    save!(kind {
        code,
        name_i18n,
        target: t.target,
        source,
        requires_document: t.requires_document,
        active: t.active,
    })
    .await
    .map_err(code_taken)?;
    Ok(NoContent)
}
