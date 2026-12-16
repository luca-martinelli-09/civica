//! Tipi di unità organizzativa (sezione, scuola, gruppo).

use crate::http::Valid;
use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::structure::{Saved, db_error, required, valid_code};
use crate::models::{self, LegalEntityPolicy};

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct UnitType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct UnitTypeInput {
    pub code: String,
    /// Nella lingua dell'ente.
    #[validate(required.message("structure.name_required"))]
    pub name: String,
}

/// Nuovo tipo di unità. Permesso `structure.manage`.
#[utoipa::path(post, path = "/unit-types", tag = "structure", request_body = UnitTypeInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<UnitTypeInput>,
) -> laravel::Result<Created<Saved>> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let id = create!(models::UnitType {
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): name }),
    })
    .await
    .map_err(db_error)?
    .id;
    Ok(Created(Saved { id }))
}

/// Elimina un tipo che nessuna unità usa. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/unit-types/{unit_type}", tag = "structure", params(("unit_type" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`unit_type.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    removals::remove("unit_type", id, "unit_type.in_use").await?;
    Ok(NoContent)
}

/// Modifica un tipo di unità. Permesso `structure.manage`.
#[utoipa::path(put, path = "/unit-types/{unit_type}", tag = "structure", params(("unit_type" = Uuid, Path)),
    request_body = UnitTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update(
    current: CurrentAccount,
    mut kind: models::UnitType,
    Valid(input): Valid<UnitTypeInput>,
) -> laravel::Result<NoContent> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let mut name_i18n = kind.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), name.into());
    }
    save!(kind { code, name_i18n }).await.map_err(db_error)?;
    Ok(NoContent)
}
