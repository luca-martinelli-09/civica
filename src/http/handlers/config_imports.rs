//! L'import della configurazione in YAML: a vuoto mostra le differenze; applicato scrive tutto o
//! niente, con la verifica in due passaggi.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::config::{StepUp, run_import};
use crate::auth::CurrentAccount;
use crate::config_io::ConfigImportReport;
use crate::error::ErrorBody;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(req): Valid<ConfigImportRequest>,
) -> laravel::Result<Json<ConfigImportReport>> {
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
    .map_err(Into::into)
}
