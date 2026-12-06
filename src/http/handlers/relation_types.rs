//! Tipi di relazione configurabili: una delega al ritiro di un minore, un familiare, il referente
//! di un'azienda o di un Comune.

use crate::http::Valid;
use laravel::db;
use laravel::http::{Created, Json};
use laravel::model::create;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::person_relations::RelationSaved;
use crate::models::{self, RelationTarget, RelationTypePolicy};

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RelationType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// `person` o `organization`.
    pub target: String,
    /// `person` o `organization`: chi sta dal lato di partenza.
    pub source: String,
    pub requires_document: bool,
    pub active: bool,
}

/// Tipi di relazione dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/relation-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<RelationType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RelationType>>> {
    current.authorize(RelationTypePolicy::view_any, ()).await?;
    let rows = db::table("relation_type")
        .select(["id", "code"])
        .add_select([models::name_in(&current.tenant.default_locale).alias("name")])
        .add_select(["target", "source", "requires_document", "active"])
        .order_by(db::raw!("not active").asc())
        .order_by("name")
        .get()
        .await?;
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
    let code = t.code.trim().to_lowercase();
    let ok = code
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid.into());
    }
    let source = t.source.unwrap_or(RelationTarget::Person);
    if source == RelationTarget::Organization && t.target == RelationTarget::Person {
        return Err(AppError::RelationSourceInvalid.into());
    }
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
    .map_err(|e| match laravel::db::is_unique_violation(&e) {
        true => AppError::CodeTaken,
        false => e.into(),
    })?
    .id;
    Ok(Created(RelationSaved { id }))
}
