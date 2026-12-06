//! Lingue (piano F13): italiano, inglese e tedesco. L'ente sceglie la lingua predefinita
//! (email, documenti, back-office di chi non ne ha scelta una); ogni account può scegliere la sua,
//! che vale per le sue email e per l'interfaccia.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::LegalEntityPolicy;
use crate::sql::Fetch as _;

/// Lingue dell'interfaccia e dei testi del backend.
pub const SUPPORTED: [&str; 3] = ["it", "en", "de"];

pub(crate) fn check(locale: &str) -> Result<(), AppError> {
    if SUPPORTED.contains(&locale) {
        Ok(())
    } else {
        Err(AppError::LocaleUnsupported)
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TenantLanguage {
    pub default_locale: String,
    pub supported: Vec<String>,
}

/// La lingua predefinita dell'ente.
#[utoipa::path(get, path = "/tenant/language", tag = "structure", security(("session" = [])),
    responses((status = 200, body = TenantLanguage)))]
pub async fn show(current: CurrentAccount) -> Json<TenantLanguage> {
    Json(TenantLanguage {
        default_locale: current.tenant.default_locale.clone(),
        supported: SUPPORTED.iter().map(|l| (*l).to_owned()).collect(),
    })
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TenantLanguageInput {
    pub default_locale: String,
}

/// Cambia la lingua predefinita dell'ente. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/language", tag = "structure", request_body = TenantLanguageInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`locale.unsupported`")))]
pub async fn update(
    current: CurrentAccount,
    Valid(l): Valid<TenantLanguageInput>,
) -> laravel::Result<NoContent> {
    check(&l.default_locale)?;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    // SQL: platform.tenant non ha un modello; `locales` è un array jsonb a cui si aggiunge la lingua
    crate::sql::query(
        "update platform.tenant set locales = case when locales @> jsonb_build_array($2::text) then locales
                                                   else locales || jsonb_build_array($2::text) end,
                default_locale = $2
         where id = $1",
    )
    .bind(current.tenant.id)
    .bind(&l.default_locale).exec()
    .await?;
    Ok(NoContent)
}
