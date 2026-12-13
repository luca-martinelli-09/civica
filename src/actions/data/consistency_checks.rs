//! Le query di `http::handlers::consistency_checks`.

use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::checks::{MESSAGE, NAME};
use crate::error::AppError;
use crate::sql::Fetch as _;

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

/// I controlli dell'ente, con nome e messaggio nella lingua `locale`.
pub async fn list(locale: &str) -> laravel::Result<Vec<Check>> {
    // SQL: `consistency_check` resta senza modello
    crate::sql::query_built(&format!(
        "select id, code, {NAME} as name, condition, params, severity, enforce_on, {MESSAGE} as message, active
         from consistency_check order by not active, 3"
    ))
    .bind(locale)
    .all()
    .await
}

/// Crea un controllo con il codice già pulito: il suo id.
pub async fn insert(code: &str, locale: &str, c: &CheckInput) -> Result<Uuid, AppError> {
    // SQL: come sopra, e il messaggio vuoto non entra nel jsonb
    crate::sql::query(
        "insert into consistency_check (code, name_i18n, condition, params, severity, enforce_on, message_i18n, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7,
                 case when $8 = '' then '{}'::jsonb else jsonb_build_object($2::text, $8::text) end, $9)
         returning id",
    )
    .bind(code)
    .bind(locale)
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
    })
}

/// Modifica un controllo: le righe cambiate.
pub async fn update(id: Uuid, code: &str, locale: &str, c: &CheckInput) -> Result<u64, AppError> {
    // SQL: come sopra; i nomi nelle altre lingue restano (fusione dei jsonb)
    crate::sql::query(
        "update consistency_check set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                condition = $5, params = $6, severity = $7, enforce_on = $8,
                message_i18n = case when $9 = '' then message_i18n - $3 else message_i18n || jsonb_build_object($3::text, $9::text) end,
                active = $10
         where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(locale)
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
    })
}
