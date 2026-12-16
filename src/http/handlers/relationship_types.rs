//! Tipi di rapporto con l'ente oltre al socio (staff, volontario, animatore), con i requisiti:
//! età minima e, sotto una certa età, l'autorizzazione di un tutore che può firmare.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::actions::data::relationship_types::RelationshipType;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, RelationshipTypePolicy};

/// Tipi di rapporto dell'ente. Servono a chi assegna i rapporti: permesso `person.read`.
#[utoipa::path(get, path = "/relationship-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<RelationshipType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<RelationshipType>>> {
    current
        .authorize(RelationshipTypePolicy::view_any, ())
        .await?;
    let rows =
        crate::actions::data::relationship_types::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RelationshipTypeInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    pub min_age: Option<i16>,
    pub guardian_consent_under: Option<i16>,
    /// Assente = `one`.
    pub guardian_consent_rule: Option<String>,
    pub active: bool,
}

/// La regola dei tutori del tipo, `one` se assente.
fn rule(t: &RelationshipTypeInput) -> Result<String, AppError> {
    let rule = t.guardian_consent_rule.as_deref().unwrap_or("one");
    match crate::actions::signatures::RULES.contains(&rule) {
        true => Ok(rule.to_owned()),
        false => Err(AppError::GuardianRuleInvalid),
    }
}

fn validate_type(t: &RelationshipTypeInput) -> Result<(String, String), AppError> {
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
    let name = t.name.trim();
    if t.min_age.is_some_and(|a| !(0..=120).contains(&a))
        || t.guardian_consent_under
            .is_some_and(|a| !(0..=18).contains(&a))
    {
        return Err(AppError::AgeInvalid);
    }
    Ok((code, name.to_owned()))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RelationshipSaved {
    pub id: Uuid,
}

/// Nuovo tipo di rapporto. Permesso `structure.manage`.
#[utoipa::path(post, path = "/relationship-types", tag = "persons", request_body = RelationshipTypeInput,
    security(("session" = [])),
    responses((status = 201, body = RelationshipSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `relationship.age_invalid`, `relationship.guardian_rule_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<RelationshipTypeInput>,
) -> laravel::Result<Created<RelationshipSaved>> {
    let (code, name) = validate_type(&t)?;
    let guardian_consent_rule = rule(&t)?;
    current
        .authorize(RelationshipTypePolicy::create, ())
        .await?;
    let mut name_i18n = Map::new();
    name_i18n.insert(current.tenant.default_locale.clone(), name.into());
    let id = create!(models::RelationshipType {
        code,
        name_i18n: Value::Object(name_i18n),
        min_age: t.min_age,
        guardian_consent_under: t.guardian_consent_under,
        guardian_consent_rule,
        active: t.active,
    })
    .await
    .map_err(code_taken)?
    .id;
    Ok(Created(RelationshipSaved { id }))
}

/// Modifica un tipo di rapporto. Permesso `structure.manage`.
#[utoipa::path(put, path = "/relationship-types/{relationship_type}", tag = "persons", params(("relationship_type" = Uuid, Path)),
    request_body = RelationshipTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut kind: models::RelationshipType,
    Valid(t): Valid<RelationshipTypeInput>,
) -> laravel::Result<NoContent> {
    let (code, name) = validate_type(&t)?;
    let guardian_consent_rule = rule(&t)?;
    current
        .authorize(RelationshipTypePolicy::update, &kind)
        .await?;
    let mut name_i18n = kind.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), name.into());
    }
    update!(kind {
        code,
        name_i18n,
        min_age: t.min_age,
        guardian_consent_under: t.guardian_consent_under,
        guardian_consent_rule,
        active: t.active,
    })
    .await
    .map_err(code_taken)?;
    Ok(NoContent)
}

fn code_taken(e: laravel::Error) -> AppError {
    match laravel::db::is_unique_violation(&e) {
        true => AppError::CodeTaken,
        false => e.into(),
    }
}

/// Elimina un tipo che nessun rapporto e nessuna regola usa. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/relationship-types/{relationship_type}", tag = "persons", params(("relationship_type" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`relationship_type.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current
        .authorize(RelationshipTypePolicy::create, ())
        .await?;
    let code = removals::code_of("relationship_type", id).await?;
    let named = removals::named_in_conditions("person.relationships", Some(&code)).await?;
    removals::refuse_if(named, "relationship_type.in_use")?;
    removals::remove("relationship_type", id, "relationship_type.in_use").await?;
    Ok(NoContent)
}
