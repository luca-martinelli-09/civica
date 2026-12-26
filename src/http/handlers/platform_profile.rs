//! Il profilo dell'operatore della console: nome ed email, password (con quella attuale, poi le
//! altre sessioni si chiudono), verifica in due passaggi (nuovi codici di recupero con un codice
//! dell'app) e le sessioni aperte, da chiudere una a una o tutte tranne questa.

use crate::http::Valid;
use laravel::http::{Json, NoContent};

use crate::actions::data::platform_profile::OperatorProfile;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_operators::{OperatorInput, change, checked};

/// Tentativi di password attuale o codice dal profilo, per operatore, in 15 minuti.
pub(crate) async fn count_attempt(operator: &Operator) -> Result<(), AppError> {
    if crate::guard::hit(&format!("operator-profile|{}", operator.id), 900).await? > 10 {
        return Err(AppError::TooManyAttempts);
    }
    Ok(())
}

/// Il profilo dell'operatore, con le sessioni ancora aperte.
#[utoipa::path(get, path = "/platform/profile", tag = "platform",
    responses((status = 200, body = OperatorProfile), (status = 401, body = ErrorBody)))]
pub async fn show(operator: Operator) -> laravel::Result<Json<OperatorProfile>> {
    let profile =
        crate::actions::data::platform_profile::profile(operator.id, operator.session_id).await?;
    Ok(Json(profile))
}

/// Cambia nome ed email dell'operatore.
#[utoipa::path(put, path = "/platform/profile", tag = "platform", request_body = OperatorInput,
    responses((status = 204), (status = 400, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.email_taken`")))]
pub async fn update(
    operator: Operator,
    Valid(o): Valid<OperatorInput>,
) -> laravel::Result<NoContent> {
    let (name, email) = checked(&o, Some(operator.id)).await?;
    if email != operator.email {
        operator.require_recent_login().await?;
    }
    change(&operator, operator.id, &name, &email, "profile.update").await?;
    Ok(NoContent)
}
