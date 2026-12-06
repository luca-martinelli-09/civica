//! Controlli di coerenza dell'ente: elenco, creazione e modifica, con la condizione validata sul
//! catalogo della grammatica unica.

use crate::http::Valid;
use laravel::http::{Created, IntoResponse as _, Json, NoContent, Response};
use laravel::prelude::{Params, StatusCode};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::checks::{MESSAGE, NAME};
use crate::actions::conditions::{self, ConditionError};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};
use crate::sql::Fetch as _;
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Check {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    #[schema(value_type = Object)]
    pub condition: Value,
    #[schema(value_type = Object)]
    pub params: Value,
    /// `info`, `warn`, `approval`, `block`.
    pub severity: String,
    /// Operazioni in cui interviene; vuoto = solo negli elenchi.
    #[sqlx(json)]
    pub enforce_on: Vec<String>,
    /// Testo mostrato, con segnaposto MiniJinja (`{{ params.giorni }}`).
    pub message: String,
    pub active: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CheckInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    #[schema(value_type = Object)]
    pub condition: Value,
    #[serde(default = "empty_object")]
    #[schema(value_type = Object)]
    pub params: Value,
    #[serde(default = "warn")]
    pub severity: String,
    #[serde(default)]
    pub enforce_on: Vec<String>,
    #[serde(default)]
    pub message: String,
    #[serde(default = "yes")]
    pub active: bool,
}

fn empty_object() -> Value {
    json!({})
}
fn warn() -> String {
    "warn".into()
}
fn yes() -> bool {
    true
}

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
    // SQL: `consistency_check` resta senza modello
    let rows = crate::sql::query_built(&format!(
        "select id, code, {NAME} as name, condition, params, severity, enforce_on, {MESSAGE} as message, active
         from consistency_check order by not active, 3"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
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
    // SQL: come sopra, e il messaggio vuoto non entra nel jsonb
    let id: Uuid = crate::sql::query(
        "insert into consistency_check (code, name_i18n, condition, params, severity, enforce_on, message_i18n, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7,
                 case when $8 = '' then '{}'::jsonb else jsonb_build_object($2::text, $8::text) end, $9)
         returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(c.name.trim())
    .bind(&c.condition)
    .bind(&c.params)
    .bind(&c.severity)
    .bind(serde_json::json!(c.enforce_on))
    .bind(c.message.trim())
    .bind(c.active).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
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
    // SQL: come sopra; i nomi nelle altre lingue restano (fusione dei jsonb)
    let done = crate::sql::query(
        "update consistency_check set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                condition = $5, params = $6, severity = $7, enforce_on = $8,
                message_i18n = case when $9 = '' then message_i18n - $3 else message_i18n || jsonb_build_object($3::text, $9::text) end,
                active = $10
         where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(c.name.trim())
    .bind(&c.condition)
    .bind(&c.params)
    .bind(&c.severity)
    .bind(serde_json::json!(c.enforce_on))
    .bind(c.message.trim())
    .bind(c.active).exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent.into_response())
}
