//! Tipi di unità organizzativa (sezione, scuola, gruppo).

use crate::http::Valid;
use laravel::db;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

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
