//! Controlli di coerenza (analisi §17.1 regola 6): una condizione sulla grammatica unica che,
//! quando è vera, segnala un problema. Il livello va da `info` a `block`, predefinito `warn`;
//! `enforce_on` dice in quali operazioni il controllo interviene (presenze, convocazioni…).

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::db::{self, col};

use crate::auth::CurrentAccount;
use crate::conditions::{self, ConditionError};
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};
use crate::templates;

const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";
const MESSAGE: &str = "coalesce(message_i18n ->> $1, message_i18n ->> 'it', (select value from jsonb_each_text(message_i18n) limit 1), '')";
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
    pub enforce_on: Vec<String>,
    /// Testo mostrato, con segnaposto MiniJinja (`{{ params.giorni }}`).
    pub message: String,
    pub active: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CheckInput {
    pub code: String,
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
pub struct Finding {
    pub check_id: Uuid,
    pub name: String,
    pub severity: String,
    pub message: String,
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct FlaggedPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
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

fn message(source: &str, params: &Value, fallback: &str) -> String {
    if source.trim().is_empty() {
        return fallback.to_owned();
    }
    templates::render(source, &json!({ "params": params })).unwrap_or_else(|_| fallback.to_owned())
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
    if c.name.trim().is_empty() {
        return Err(AppError::NameRequired);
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
pub async fn list(current: CurrentAccount) -> Result<Json<Vec<Check>>, AppError> {
    current.require(PERSON_READ).await?;
    // SQL: `consistency_check` resta senza modello: `enforce_on` è un array `text[]`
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
pub async fn create(
    current: CurrentAccount,
    Json(c): Json<CheckInput>,
) -> Result<axum::response::Response, AppError> {
    use axum::response::IntoResponse;
    current.require(STRUCTURE_MANAGE).await?;
    let (code, valid) = check_input(&current, &c).await?;
    if let Err(error) = valid {
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(CheckError { error })).into_response());
    }
    // SQL: come sopra (`enforce_on`), e il messaggio vuoto non entra nel jsonb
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
    .bind(&c.enforce_on)
    .bind(c.message.trim())
    .bind(c.active).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    Ok((StatusCode::CREATED, Json(CheckSaved { id })).into_response())
}

/// Modifica un controllo (anche il livello: da avviso a blocco e ritorno). Permesso `structure.manage`.
#[utoipa::path(put, path = "/consistency-checks/{consistency_check}", tag = "structure", params(("consistency_check" = Uuid, Path)),
    request_body = CheckInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 422, body = CheckError, description = "Condizione non valida"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<CheckInput>,
) -> Result<axum::response::Response, AppError> {
    use axum::response::IntoResponse;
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
    .bind(&c.enforce_on)
    .bind(c.message.trim())
    .bind(c.active).exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

struct Active {
    id: Uuid,
    name: String,
    condition: Value,
    params: Value,
    severity: String,
    message: String,
}

async fn active(locale: &str, operation: Option<&str>) -> Result<Vec<Active>, AppError> {
    // SQL: `any(enforce_on)` sull'array e ordine per livello con `array_position`
    let rows: Vec<(Uuid, String, Value, Value, String, String)> =
        crate::sql::query_built(&format!(
            "select id, {NAME}, condition, params, severity, {MESSAGE} from consistency_check
         where active and entity = 'person' and ($2::text is null or $2 = any(enforce_on))
         order by array_position(array['block', 'approval', 'warn', 'info'], severity), 2"
        ))
        .bind(locale)
        .bind(operation)
        .all()
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, condition, params, severity, message)| Active {
            id,
            name,
            condition,
            params,
            severity,
            message,
        })
        .collect())
}

/// Controlli che scattano su una persona: tutti, o solo quelli di un'operazione.
pub async fn person_findings(
    locale: &str,
    person: Uuid,
    operation: Option<&str>,
) -> Result<Vec<Finding>, AppError> {
    let checks = active(locale, operation).await?;
    if checks.is_empty() {
        return Ok(vec![]);
    }
    let today = crate::tenancy::today().await?;
    let facts = conditions::person_facts(person, today).await?;
    Ok(checks
        .into_iter()
        .filter(|c| {
            conditions::bind_params(&c.condition, &c.params)
                .is_ok_and(|bound| conditions::evaluate(&bound, &facts))
        })
        .map(|c| Finding {
            check_id: c.id,
            message: message(&c.message, &c.params, &c.name),
            name: c.name,
            severity: c.severity,
        })
        .collect())
}

/// Da chiamare in ogni operazione elencata in `enforce_on` (presenze, convocazioni…): un controllo
/// a `block` ferma l'operazione, gli altri tornano come avvisi da mostrare.
pub async fn enforce(
    locale: &str,
    person: Uuid,
    operation: &str,
) -> Result<Vec<Finding>, AppError> {
    let findings = person_findings(locale, person, Some(operation)).await?;
    if let Some(block) = findings.iter().find(|f| f.severity == "block") {
        return Err(AppError::CheckBlocked(block.message.clone()));
    }
    Ok(findings)
}

/// Controlli che scattano oggi su una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/checks", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Finding>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<Finding>>, AppError> {
    current.require(PERSON_READ).await?;
    let findings = person_findings(&current.tenant.default_locale, person, None).await?;
    Ok(Json(findings))
}

/// Persone segnalate oggi da un controllo. Permesso `person.read`.
#[utoipa::path(get, path = "/consistency-checks/{consistency_check}/people", tag = "structure", params(("consistency_check" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<FlaggedPerson>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn people(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<FlaggedPerson>>, AppError> {
    current.require(PERSON_READ).await?;
    let (condition, params): (Value, Value) = db::table("consistency_check")
        .select(["condition", "params"])
        .filter(col("id").eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let bound = conditions::bind_params(&condition, &params).map_err(|_| AppError::CheckInvalid)?;
    let persons: Vec<FlaggedPerson> = db::table("person")
        .select(["id", "first_name", "last_name"])
        .filter(col("deleted_at").is_null() & col("merged_into_person_id").is_null())
        .filter(col("deceased_on").is_null())
        .order_by("last_name")
        .order_by("first_name")
        .get()
        .await?;
    let today = crate::tenancy::today().await?;
    let mut flagged = Vec::new();
    // shortcut: i fatti si leggono una persona alla volta; con migliaia di persone servirà
    // leggerli in blocco (o tradurre la condizione in SQL)
    for p in persons {
        let facts = conditions::person_facts(p.id, today).await?;
        if conditions::evaluate(&bound, &facts) {
            flagged.push(p);
        }
    }
    Ok(Json(flagged))
}
