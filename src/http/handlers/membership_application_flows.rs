//! Il modulo della domanda di ammissione dall'area personale scelto dall'ente: gli step come nella
//! registrazione, con in più i campi del socio, che si salvano sulla domanda.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use serde_json::json;

use crate::actions::data::family_signups::set_application_flow;
use crate::actions::signup_flow::{Catalog, Form, check};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::family_signup_flows::SignupFlowInput;
use crate::http::handlers::family_signup_settings::{FamilySignupSettings, settings};
use crate::permissions::STRUCTURE_MANAGE;

/// Il modulo della domanda, o quello predefinito, e le voci che si possono aggiungere.
/// Permesso `structure.manage`.
#[utoipa::path(get, path = "/tenant/membership-application-flow", tag = "members", security(("session" = [])),
    responses((status = 200, body = FamilySignupSettings), (status = 403, body = ErrorBody)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<FamilySignupSettings>> {
    current.require(STRUCTURE_MANAGE).await?;
    Ok(Json(settings(&current, Form::Application).await?))
}

/// Salva gli step della domanda, o torna a quelli predefiniti; i dati della persona già sulla
/// scheda si mostrano compilati. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/membership-application-flow", tag = "members", request_body = SignupFlowInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`signup_flow.invalid`, col motivo"),
              (status = 403, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(input): Valid<SignupFlowInput>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    let flow = match input.flow {
        Some(sent) => {
            let catalog =
                Catalog::load_for(&current.tenant.default_locale, Form::Application).await?;
            Some(json!(check(sent, &catalog, Form::Application)?))
        }
        None => None,
    };
    set_application_flow(current.tenant.id, flow).await?;
    Ok(NoContent)
}
