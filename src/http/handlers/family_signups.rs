//! La registrazione delle famiglie dal portale: se l'ente lo consente, chi non ha un account si
//! registra da solo (nome, cognome, email) e riceve il link per scegliere la password, lo stesso
//! degli inviti, che prova anche che l'email è sua.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::db::{self, col, values};
use laravel::http::NoContent;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::accounts::{invite_person, remind};
use crate::actions::families::{adult, email_is, person_for};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::Account;
use crate::permissions::STRUCTURE_MANAGE;
use crate::tenancy::Tenant;
use crate::tenancy::origin;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FamilySignupSetting {
    pub enabled: bool,
}

/// Accende o spegne la registrazione delle famiglie dal portale. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/family-signup", tag = "portal", request_body = FamilySignupSetting,
    security(("session" = [])), responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn set_enabled(
    current: CurrentAccount,
    Valid(s): Valid<FamilySignupSetting>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    db::table("platform.tenant")
        .filter(col("id").eq(current.tenant.id))
        .update(values! { family_signup: s.enabled })
        .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FamilySignup {
    #[validate(required.message("person.name_required"))]
    pub first_name: String,
    #[validate(required.message("person.name_required"))]
    pub last_name: String,
    pub email: String,
}

/// Registrazione di una famiglia, senza accesso: arriva per email il link per scegliere la password
/// (o, a chi ha già un account, un link di accesso). Risponde sempre 204, così non rivela chi ha
/// già un account. 404 se l'ente non la consente.
#[utoipa::path(post, path = "/public/family-signup", tag = "portal", request_body = FamilySignup,
    responses((status = 204), (status = 400, body = ErrorBody, description = "`person.name_required`, `person.email_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: l'ente non accetta registrazioni")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Valid(r): Valid<FamilySignup>,
) -> laravel::Result<NoContent> {
    if !tenant.family_signup {
        return Err(AppError::NotFound.into());
    }
    let input = adult(r.first_name, r.last_name, r.email)?;
    let email = input.email.clone().unwrap_or_default();
    let origin = origin(&headers, state.secure_cookies);
    let account = Account::query()
        .filter(email_is(&email))
        .first()
        .await?
        .map(|a| (a.id, a.person_id, a.status));
    match account {
        Some((id, _, status)) if status == "active" => remind(&tenant, id, &origin).await?,
        Some((_, person, status)) if status == "invited" => {
            invite_person(&tenant, person, &email, &origin).await?;
        }
        // account sospeso o chiuso: decide la segreteria
        Some(_) => {}
        None => {
            let person = person_for(input).await?;
            invite_person(&tenant, person, &email, &origin).await?;
        }
    }
    Ok(NoContent)
}
