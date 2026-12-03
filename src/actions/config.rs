//! La configurazione dell'ente in YAML fuori dagli handler: la traccia di ogni passaggio in
//! `config_snapshot` e l'import (a vuoto o applicato), usato anche dai profili.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::actions::two_factor;
use crate::auth::CurrentAccount;
use crate::config_io::{self, ConfigImportReport, FORMAT_VERSION};
use crate::error::AppError;
use crate::models::TenantProfile;
use crate::permissions::CONFIG_IMPORT;
use crate::sql::Fetch as _;
use crate::tenancy::start_operation;
use laravel::model::row;

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn record(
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
                two_factor::step_up(state, current, code)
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
