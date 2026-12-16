//! Controlli di coerenza dell'ente: elenco, creazione e modifica, con la condizione validata sul
//! catalogo della grammatica unica.

use crate::http::Valid;
use laravel::http::{Created, IntoResponse as _, Json, NoContent, Response};
use laravel::prelude::{Params, StatusCode};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::actions::conditions::{self, ConditionError};
use crate::actions::data::consistency_checks as data;
use crate::actions::data::consistency_checks::{Check, CheckInput};
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};
use crate::templates;

const SEVERITIES: [&str; 4] = ["info", "warn", "approval", "block"];
const OPERATIONS: [&str; 7] = [
    "enrollment",
    "attendance",
    "booking",
    "payment",
    "refund",
    "register",
    "document",
];

#[derive(Serialize, utoipa::ToSchema)]
pub struct CheckSaved {
    pub id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CheckError {
    /// Primo errore della condizione, come nella pagina Regole.
    pub error: ConditionError,
}

/// Controlla l'input; la condizione si valida con i parametri già sostituiti.
async fn check_input(
    current: &CurrentAccount,
    c: &CheckInput,
) -> Result<(String, Result<(), ConditionError>), AppError> {
    let code = c.code.trim().to_lowercase();
    let ok = !code.is_empty()
        && code
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    if !SEVERITIES.contains(&c.severity.as_str())
        || !c
            .enforce_on
            .iter()
            .all(|o| OPERATIONS.contains(&o.as_str()))
        || !c.params.is_object()
    {
        return Err(AppError::CheckInvalid);
    }
    templates::render(&c.message, &json!({ "params": c.params }))
        .map_err(AppError::TemplateInvalid)?;
    let catalog = conditions::catalog(&current.tenant.default_locale).await?;
    let valid = conditions::bind_params(&c.condition, &c.params)
        .and_then(|bound| conditions::validate(&bound, &catalog));
    Ok((code, valid))
}

/// Controlli dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/consistency-checks", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Check>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Check>>> {
    current.require(PERSON_READ).await?;
    let rows = data::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

/// Nuovo controllo; senza livello nasce come avviso (`warn`). Permesso `structure.manage`.
#[utoipa::path(post, path = "/consistency-checks", tag = "structure", request_body = CheckInput,
    security(("session" = [])),
    responses((status = 201, body = CheckSaved),
              (status = 422, body = CheckError, description = "Condizione non valida"),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `check.invalid`, `template.invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<CheckInput>,
) -> laravel::Result<Response> {
    current.require(STRUCTURE_MANAGE).await?;
    let (code, valid) = check_input(&current, &c).await?;
    if let Err(error) = valid {
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(CheckError { error })).into_response());
    }
    let id = data::insert(&code, &current.tenant.default_locale, &c).await?;
    Ok(Created(CheckSaved { id }).into_response())
}

/// Modifica un controllo (anche il livello: da avviso a blocco e ritorno). Permesso `structure.manage`.
#[utoipa::path(put, path = "/consistency-checks/{consistency_check}", tag = "structure", params(("consistency_check" = Uuid, Path)),
    request_body = CheckInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 422, body = CheckError, description = "Condizione non valida"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<CheckInput>,
) -> laravel::Result<Response> {
    current.require(STRUCTURE_MANAGE).await?;
    let (code, valid) = check_input(&current, &c).await?;
    if let Err(error) = valid {
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(CheckError { error })).into_response());
    }
    let done = data::update(id, &code, &current.tenant.default_locale, &c).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent.into_response())
}

/// Elimina un controllo. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/consistency-checks/{consistency_check}", tag = "structure", params(("consistency_check" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    removals::remove("consistency_check", id, "in_use").await?;
    Ok(NoContent)
}
