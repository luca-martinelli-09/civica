//! Profili della piattaforma (analisi §17.3): l'elenco con la versione applicata all'ente, e la
//! prova o l'applicazione di un profilo, che è un import della sua configurazione.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;

use crate::AppState;
use crate::actions::config::{StepUp, run_import};
use crate::actions::profiles::PROFILES;
use crate::auth::CurrentAccount;
use crate::config_io::ConfigImportReport;
use crate::error::{AppError, ErrorBody};
use crate::models::{PersonPolicy, TenantProfile};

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
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ProfileInfo>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let applied = TenantProfile::all().await?;
    Ok(Json(
        PROFILES
            .iter()
            .map(|p| ProfileInfo {
                code: p.code.into(),
                name: p.name.into(),
                description: p.description.into(),
                version: p.version,
                applied_version: applied
                    .iter()
                    .find(|a| a.profile_code == p.code)
                    .map(|a| a.profile_version),
            })
            .collect(),
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(code): Params<String>,
    Valid(req): Valid<ProfileApply>,
) -> laravel::Result<Json<ConfigImportReport>> {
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
    .map_err(Into::into)
}
