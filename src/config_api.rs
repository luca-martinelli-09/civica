//! API della configurazione in YAML: esportazione, importazione a vuoto o applicata, JSON Schema
//! del formato. Ogni passaggio resta in `config_snapshot`.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Query;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::config_io::{self, ConfigImportReport, FORMAT_VERSION};
use crate::error::{AppError, ErrorBody};
use crate::models::TenantProfile;
use crate::permissions::{CONFIG_EXPORT, CONFIG_IMPORT};
use crate::tenancy::start_operation;
use crate::twofa;
use laravel::model::row;

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ExportQuery {
    /// Sezioni separate da virgola; assente = tutte.
    pub sections: Option<String>,
}

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[allow(clippy::too_many_arguments)]
async fn record(
    direction: &str,
    sections: Vec<String>,
    text: &str,
    mode: Option<&str>,
    status: &str,
    diff: Option<Value>,
    operation: Option<Uuid>,
) -> Result<(), AppError> {
    // SQL: `config_snapshot` resta senza modello: `sections` è un array `text[]`
    crate::sql::query(
        "insert into config_snapshot (direction, format_version, sections, sha256, mode, status, diff, operation_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(direction)
    .bind(FORMAT_VERSION)
    .bind(sections)
    .bind(sha(text))
    .bind(mode)
    .bind(status)
    .bind(diff)
    .bind(operation).exec()
    .await?;
    Ok(())
}

/// Configurazione dell'ente in YAML: riferimenti per codice, niente dati delle persone né segreti.
/// Permesso `config.export`.
#[utoipa::path(get, path = "/config/export", tag = "structure", params(ExportQuery), security(("session" = [])),
    responses((status = 200, description = "File YAML", content_type = "application/yaml"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn export(
    current: CurrentAccount,
    Query(q): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let only: Vec<String> = q
        .sections
        .map(|s| {
            s.split(',')
                .map(|x| x.trim().to_owned())
                .filter(|x| !x.is_empty())
                .collect()
        })
        .unwrap_or_default();
    current.require(CONFIG_EXPORT).await?;
    let mut doc = config_io::export(&only).await?;
    doc["exported_at"] = json!(chrono::Utc::now().to_rfc3339());
    let text =
        serde_norway::to_string(&yaml(&doc)).map_err(|e| AppError::Internal(e.to_string()))?;
    let mut sections: Vec<String> = doc
        .as_object()
        .map(|m| {
            m.keys()
                .filter(|k| !k.ends_with("_at") && *k != "format_version")
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    // in ordine alfabetico, come con la mappa ordinata di serde_json prima di Laravel
    sections.sort();
    record("export", sections, &text, None, "valid", None, None).await?;
    let mut res = text.into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/yaml; charset=utf-8"),
    );
    let name = format!(
        "attachment; filename=\"configurazione-{}.yaml\"",
        current.tenant.slug
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&name).map_err(|e| AppError::Internal(e.to_string()))?,
    );
    Ok(res)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ConfigImportRequest {
    /// Il file YAML.
    pub yaml: String,
    /// `dry_run` (solo differenze) o `apply`.
    pub mode: String,
    /// Codice della verifica in due passaggi, obbligatorio per `apply`.
    pub code: Option<String>,
    /// Permessi delicati confermati, come `ruolo:permesso`.
    #[serde(default)]
    pub confirm: Vec<String>,
}

/// Importa la configurazione: a vuoto mostra le differenze; applicata scrive tutto o niente, e
/// vuole un codice della verifica in due passaggi. Le rimozioni restano proposte.
/// Permesso `config.import`.
#[utoipa::path(post, path = "/config/import", tag = "structure", request_body = ConfigImportRequest,
    security(("session" = [])),
    responses((status = 200, body = ConfigImportReport),
              (status = 400, body = ErrorBody, description = "`config.invalid` (con `detail`), `auth.invalid_code`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`, `auth.two_factor_setup_required`")))]
pub async fn import(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<ConfigImportRequest>,
) -> Result<Json<ConfigImportReport>, AppError> {
    run_import(
        &state,
        &current,
        &req.yaml,
        &req.mode,
        StepUp::Code(req.code.as_deref()),
        &req.confirm,
        None,
    )
    .await
    .map(Json)
}

/// Come si verifica chi applica un import.
pub(crate) enum StepUp<'a> {
    /// Il codice della verifica in due passaggi (obbligatorio per applicare).
    Code(Option<&'a str>),
    /// Già verificato: l'amministratore che ha appena attivato l'ente.
    Trusted,
}

/// Import di un file YAML, usato anche dai profili: con `profile` (codice e versione) un import
/// applicato registra il profilo nell'ente.
pub(crate) async fn run_import(
    state: &AppState,
    current: &CurrentAccount,
    yaml: &str,
    mode: &str,
    step_up: StepUp<'_>,
    confirm: &[String],
    profile: Option<(&str, i32)>,
) -> Result<ConfigImportReport, AppError> {
    let apply = match mode {
        "apply" => true,
        "dry_run" => false,
        _ => return Err(AppError::ConfigInvalid("mode: dry_run o apply".into())),
    };
    let doc: Value = serde_norway::from_str(yaml)
        .map_err(|e| AppError::ConfigInvalid(format!("YAML non leggibile: {e}")))?;
    if let (true, StepUp::Code(code)) = (apply, step_up) {
        // il codice si consuma in una transazione sua: anche se l'import fallisce non vale più
        current.require(CONFIG_IMPORT).await?;
        current
            .detached(async || {
                twofa::step_up(state, current, code)
                    .await
                    .map_err(laravel::Error::from)
            })
            .await?;
    }
    current.require(CONFIG_IMPORT).await?;
    let operation = start_operation().await?;
    // la prova a vuoto si annulla col suo savepoint e tiene il resoconto
    let mut dry_run = None;
    let outcome = crate::sql::savepoint(async || {
        let report = config_io::import(current, &doc, confirm).await?;
        if apply {
            return Ok(report);
        }
        dry_run = Some(report);
        Err(AppError::Internal("prova a vuoto".into()))
    })
    .await;
    let outcome = match (outcome, dry_run) {
        (Err(_), Some(report)) => Ok(report),
        (outcome, _) => outcome,
    };
    let mut sections: Vec<String> = doc
        .as_object()
        .map(|m| {
            m.keys()
                .filter(|k| config_io::section_names().contains(&k.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    // in ordine alfabetico, come con la mappa ordinata di serde_json prima di Laravel
    sections.sort();

    match outcome {
        Ok(report) if apply => {
            record(
                "import",
                sections,
                yaml,
                Some(mode),
                "applied",
                Some(json!(report.sections)),
                Some(operation),
            )
            .await?;
            if let Some((profile, version)) = profile {
                TenantProfile::upsert(
                    [row!(TenantProfile {
                        profile_code: profile,
                        profile_version: version,
                        applied_at: laravel::now(),
                    })],
                    (TenantProfile::tenant_id, TenantProfile::profile_code),
                    (TenantProfile::profile_version, TenantProfile::applied_at),
                )
                .await?;
            }
            Ok(report)
        }
        outcome => {
            // prova a vuoto, o errore: niente di quanto scritto resta; resta solo la traccia,
            // anche quando la richiesta finisce con l'errore
            let (status, diff) = match &outcome {
                Ok(r) => ("valid", Some(json!(r.sections))),
                Err(e) => ("invalid", Some(json!({"error": e.to_string()}))),
            };
            current
                .detached(async || {
                    record("import", sections, yaml, Some(mode), status, diff, None)
                        .await
                        .map_err(laravel::Error::from)
                })
                .await?;
            outcome
        }
    }
}

/// JSON Schema del formato YAML, per validare un file anche fuori dalla piattaforma.
#[utoipa::path(get, path = "/config/schema", tag = "structure",
    responses((status = 200, description = "JSON Schema", body = Object)))]
pub async fn schema() -> Json<Value> {
    Json(config_io::json_schema())
}

/// Il documento come valore YAML: con `arbitrary_precision` (accesa da Laravel) un numero di
/// serde_json si serializza come una mappa, e le chiavi seguono l'ordine d'inserimento. Qui i
/// numeri restano numeri e le chiavi vanno in ordine alfabetico, come prima.
fn yaml(v: &serde_json::Value) -> serde_norway::Value {
    use serde_json::Value as J;
    use serde_norway::Value as Y;
    match v {
        J::Null => Y::Null,
        J::Bool(b) => Y::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map(|i| Y::Number(i.into()))
            .or_else(|| n.as_u64().map(|u| Y::Number(u.into())))
            .unwrap_or_else(|| Y::Number(n.as_f64().unwrap_or(f64::NAN).into())),
        J::String(s) => Y::String(s.clone()),
        J::Array(items) => Y::Sequence(items.iter().map(yaml).collect()),
        J::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            Y::Mapping(
                keys.into_iter()
                    .map(|k| (Y::String(k.clone()), yaml(&map[k])))
                    .collect(),
            )
        }
    }
}
