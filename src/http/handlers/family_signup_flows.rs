//! Il flusso della registrazione delle famiglie scelto dall'ente.

use crate::http::Valid;
use laravel::http::NoContent;
use serde_json::{Value, json};

use crate::actions::data::family_signups::set_flow;
use crate::actions::signup_flow::{Catalog, Form, SignupFlow, check};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::STRUCTURE_MANAGE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct SignupFlowInput {
    /// `null` = torna al flusso predefinito.
    #[schema(value_type = Option<SignupFlow>)]
    pub flow: Option<Value>,
}

/// Salva gli step della registrazione, o torna a quelli predefiniti. Nome, cognome ed email ci sono
/// sempre e sono obbligatori; ogni dato compare una volta. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/family-signup/flow", tag = "portal", request_body = SignupFlowInput,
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
            let catalog = Catalog::load(&current.tenant.default_locale).await?;
            Some(json!(check(sent, &catalog, Form::Signup)?))
        }
        None => None,
    };
    set_flow(current.tenant.id, flow).await?;
    Ok(NoContent)
}
