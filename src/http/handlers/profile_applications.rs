//! La prova o l'applicazione di un profilo della piattaforma all'ente.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Inject, Params};

use crate::AppState;
use crate::actions::config::{StepUp, run_import};
use crate::actions::profiles::PROFILES;
use crate::auth::CurrentAccount;
use crate::config_io::ConfigImportReport;
use crate::error::{AppError, ErrorBody};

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
#[utoipa::path(post, path = "/profiles/{code}/application", tag = "structure", params(("code" = String, Path)),
    request_body = ProfileApply, security(("session" = [])),
    responses((status = 200, body = ConfigImportReport),
              (status = 400, body = ErrorBody, description = "`config.invalid`, `auth.invalid_code`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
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
