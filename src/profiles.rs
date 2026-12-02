//! Profili della piattaforma (analisi §17.3): pacchetti di configurazione versionati nello
//! stesso formato YAML dell'export. Applicare un profilo copia la configurazione nell'ente e ne
//! registra la versione; una versione nuova arriva come proposta di differenze (prova a vuoto),
//! mai come sovrascrittura. Un ente nuovo prende anche le voci del menu spente del profilo.

use crate::State;
use axum::Json;
use axum::extract::Path;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::config_api::{StepUp, run_import};
use crate::config_io::ConfigImportReport;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PERSON_READ;

struct Profile {
    code: &'static str,
    /// Da alzare a ogni modifica del file: è quello che fa proporre le differenze agli enti.
    version: i32,
    name: &'static str,
    description: &'static str,
    yaml: &'static str,
    /// Voci del menu spente quando un ente nuovo nasce con questo profilo (si riaccendono da
    /// Impostazioni → Organizzazione); per gli enti che già esistono non cambia nulla.
    hidden_modules: &'static [&'static str],
}

const PROFILES: [Profile; 4] = [
    Profile {
        code: "sport",
        version: 1,
        name: "Associazione sportiva",
        description: "Sezioni sportive, atleti e istruttori, certificati medici con avviso, squadre e corsi.",
        yaml: include_str!("../profiles/sport.yaml"),
        hidden_modules: &["cash", "integrations"],
    },
    Profile {
        code: "banda",
        version: 1,
        name: "Banda con scuola di musica",
        description: "Gruppo musicale e scuola, strumenti e divise, lezioni individuali con recuperi, prove.",
        yaml: include_str!("../profiles/banda.yaml"),
        hidden_modules: &["safeguarding", "section_revenue", "cash", "integrations"],
    },
    Profile {
        code: "aps",
        version: 1,
        name: "Associazione di promozione sociale",
        description: "Soci e volontari con le loro disponibilità, eventi a biglietto, turni.",
        yaml: include_str!("../profiles/aps.yaml"),
        hidden_modules: &["safeguarding", "section_revenue", "cash", "integrations"],
    },
    Profile {
        code: "oratorio",
        version: 1,
        name: "Oratorio",
        description: "Grest, catechismo e campi scuola, animatori minorenni, scheda sanitaria, deleghe al ritiro.",
        yaml: include_str!("../profiles/oratorio.yaml"),
        hidden_modules: &["section_revenue", "cash", "invoicing", "integrations"],
    },
];

#[derive(Serialize, utoipa::ToSchema)]
pub struct ProfileInfo {
    pub code: String,
    pub name: String,
    pub description: String,
    pub version: i32,
    /// Versione applicata all'ente; assente = mai applicato.
    pub applied_version: Option<i32>,
}

/// Profili disponibili, con la versione già applicata all'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/profiles", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<ProfileInfo>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<ProfileInfo>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let applied: Vec<(String, i32)> =
        sqlx::query_as("select profile_code, profile_version from tenant_profile")
            .fetch_all(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(Json(
        PROFILES
            .iter()
            .map(|p| ProfileInfo {
                code: p.code.into(),
                name: p.name.into(),
                description: p.description.into(),
                version: p.version,
                applied_version: applied.iter().find(|(c, _)| c == p.code).map(|(_, v)| *v),
            })
            .collect(),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ProfileApply {
    /// `dry_run` (differenze) o `apply`.
    pub mode: String,
    /// Codice della verifica in due passaggi, obbligatorio per `apply`.
    pub code: Option<String>,
    /// Permessi delicati confermati, come `ruolo:permesso`.
    #[serde(default)]
    pub confirm: Vec<String>,
}

/// Prova o applica un profilo: è un import della sua configurazione, con le stesse regole.
/// Permesso `config.import`.
#[utoipa::path(post, path = "/profiles/{code}/apply", tag = "structure", params(("code" = String, Path)),
    request_body = ProfileApply, security(("session" = [])),
    responses((status = 200, body = ConfigImportReport),
              (status = 400, body = ErrorBody, description = "`config.invalid`, `auth.invalid_code`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn apply(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
    Json(req): Json<ProfileApply>,
) -> Result<Json<ConfigImportReport>, AppError> {
    let p = PROFILES
        .iter()
        .find(|p| p.code == code)
        .ok_or(AppError::NotFound)?;
    run_import(
        &state,
        &current,
        p.yaml,
        &req.mode,
        StepUp::Code(req.code.as_deref()),
        &req.confirm,
        Some((p.code, p.version)),
    )
    .await
    .map(Json)
}

/// Il profilo esiste.
pub(crate) fn exists(code: &str) -> bool {
    PROFILES.iter().any(|p| p.code == code)
}

/// Applica il profilo senza la verifica in due passaggi: solo per l'ente appena attivato dal suo
/// amministratore, che non ha ancora nulla da proteggere.
pub(crate) async fn install(
    state: &AppState,
    current: &CurrentAccount,
    code: &str,
) -> Result<ConfigImportReport, AppError> {
    let p = PROFILES
        .iter()
        .find(|p| p.code == code)
        .ok_or(AppError::NotFound)?;
    let report = run_import(
        state,
        current,
        p.yaml,
        "apply",
        StepUp::Trusted,
        &[],
        Some((p.code, p.version)),
    )
    .await?;
    let mut tx = current.begin(&state.pool).await?;
    sqlx::query("update platform.tenant set hidden_modules = $2 where id = $1")
        .bind(current.tenant.id)
        .bind(p.hidden_modules)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_profilo_e_un_file_di_configurazione_valido() {
        let sections = crate::config_io::section_names();
        for p in &PROFILES {
            let doc: serde_json::Value = serde_norway::from_str(p.yaml).unwrap();
            assert_eq!(doc["format_version"], "1", "{}", p.code);
            for key in doc.as_object().unwrap().keys() {
                assert!(
                    key == "format_version" || sections.contains(&key.as_str()),
                    "{}: {key}",
                    p.code
                );
            }
            for m in p.hidden_modules {
                assert!(
                    crate::families::MODULES.contains(m),
                    "{}: modulo {m}",
                    p.code
                );
            }
            // niente di specifico di un ente: entità, identità, unità
            for own in ["legal_entities", "branding", "units"] {
                assert!(doc.get(own).is_none(), "{}: {own}", p.code);
            }
        }
    }
}
