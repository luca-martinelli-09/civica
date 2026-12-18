//! Profili della piattaforma (analisi §17.3): pacchetti di configurazione versionati nello
//! stesso formato YAML dell'export. Applicare un profilo copia la configurazione nell'ente e ne
//! registra la versione; una versione nuova arriva come proposta di differenze (prova a vuoto),
//! mai come sovrascrittura. Un ente nuovo prende anche le voci del menu spente del profilo.

use crate::AppState;
use crate::actions::config::{StepUp, run_import};
use crate::auth::CurrentAccount;
use crate::config_io::ConfigImportReport;
use crate::error::AppError;
use crate::sql::Fetch as _;

pub(crate) struct Profile {
    pub(crate) code: &'static str,
    /// Da alzare a ogni modifica del file: è quello che fa proporre le differenze agli enti.
    pub(crate) version: i32,
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) yaml: &'static str,
    /// Voci del menu spente quando un ente nuovo nasce con questo profilo (si riaccendono da
    /// Impostazioni → Organizzazione); per gli enti che già esistono non cambia nulla.
    pub(crate) hidden_modules: &'static [&'static str],
}

pub(crate) const PROFILES: [Profile; 4] = [
    Profile {
        code: "sport",
        version: 1,
        name: "Associazione sportiva",
        description: "Sezioni sportive, atleti e istruttori, certificati medici con avviso, squadre e corsi.",
        yaml: include_str!("../../profiles/sport.yaml"),
        hidden_modules: &["cash", "integrations"],
    },
    Profile {
        code: "banda",
        version: 1,
        name: "Banda con scuola di musica",
        description: "Gruppo musicale e scuola, strumenti e divise, lezioni individuali con recuperi, prove.",
        yaml: include_str!("../../profiles/banda.yaml"),
        hidden_modules: &[
            "rasd",
            "safeguarding",
            "section_revenue",
            "cash",
            "integrations",
        ],
    },
    Profile {
        code: "aps",
        version: 3,
        name: "Associazione di promozione sociale",
        description: "Soci e volontari con le loro disponibilità, eventi a biglietto, turni.",
        yaml: include_str!("../../profiles/aps.yaml"),
        hidden_modules: &[
            "rasd",
            "safeguarding",
            "section_revenue",
            "cash",
            "integrations",
        ],
    },
    Profile {
        code: "oratorio",
        version: 1,
        name: "Oratorio",
        description: "Grest, catechismo e campi scuola, animatori minorenni, scheda sanitaria, deleghe al ritiro.",
        yaml: include_str!("../../profiles/oratorio.yaml"),
        hidden_modules: &["section_revenue", "cash", "invoicing", "integrations"],
    },
];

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
    // SQL: platform.tenant non ha un modello
    crate::sql::query("update platform.tenant set hidden_modules = $2 where id = $1")
        .bind(current.tenant.id)
        .bind(serde_json::json!(p.hidden_modules))
        .exec()
        .await?;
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
            assert_eq!(doc["format"], crate::support::EXPORT_FORMAT, "{}", p.code);
            for key in doc.as_object().unwrap().keys() {
                assert!(
                    key == "format_version" || key == "format" || sections.contains(&key.as_str()),
                    "{}: {key}",
                    p.code
                );
            }
            for m in p.hidden_modules {
                assert!(
                    crate::actions::tenant_modules::MODULES.contains(m),
                    "{}: modulo {m}",
                    p.code
                );
            }
            // niente di specifico di un ente: identità, unità, dati delle entità
            for own in ["branding", "units"] {
                assert!(doc.get(own).is_none(), "{}: {own}", p.code);
            }
            // un'entità si completa con tessere e stati, mai con nome, codice fiscale o altro
            for e in doc["legal_entities"].as_array().into_iter().flatten() {
                for key in e.as_object().unwrap().keys() {
                    assert!(
                        ["code", "membership_types", "membership_status_rules"]
                            .contains(&key.as_str()),
                        "{}: legal_entities.{key}",
                        p.code
                    );
                }
            }
        }
    }
}
