//! Lingue (piano F13): italiano, inglese e tedesco. L'ente sceglie la lingua predefinita
//! (email, documenti, back-office di chi non ne ha scelta una); ogni account può scegliere la sua,
//! che vale per le sue email e per l'interfaccia.

use crate::State;
use axum::Json;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::STRUCTURE_MANAGE;

/// Lingue dell'interfaccia e dei testi del backend.
pub const SUPPORTED: [&str; 3] = ["it", "en", "de"];

fn check(locale: &str) -> Result<(), AppError> {
    if SUPPORTED.contains(&locale) {
        Ok(())
    } else {
        Err(AppError::LocaleUnsupported)
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LocaleInput {
    /// `it`, `en`, `de`; assente = quella dell'ente.
    pub locale: Option<String>,
}

/// La lingua dell'account (interfaccia ed email).
#[utoipa::path(put, path = "/me/locale", tag = "auth", request_body = LocaleInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`locale.unsupported`")))]
pub async fn set_mine(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(l): Json<LocaleInput>,
) -> Result<StatusCode, AppError> {
    if let Some(locale) = &l.locale {
        check(locale)?;
    }
    let mut tx = current.begin(&state.pool).await?;
    sqlx::query("update account set locale = $2 where id = $1")
        .bind(current.id)
        .bind(&l.locale)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TenantLanguage {
    pub default_locale: String,
    pub supported: Vec<String>,
}

/// La lingua predefinita dell'ente.
#[utoipa::path(get, path = "/tenant/language", tag = "structure", security(("session" = [])),
    responses((status = 200, body = TenantLanguage)))]
pub async fn tenant(current: CurrentAccount) -> Json<TenantLanguage> {
    Json(TenantLanguage {
        default_locale: current.tenant.default_locale.clone(),
        supported: SUPPORTED.iter().map(|l| (*l).to_owned()).collect(),
    })
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TenantLanguageInput {
    pub default_locale: String,
}

/// Cambia la lingua predefinita dell'ente. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/language", tag = "structure", request_body = TenantLanguageInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`locale.unsupported`")))]
pub async fn set_tenant(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(l): Json<TenantLanguageInput>,
) -> Result<StatusCode, AppError> {
    check(&l.default_locale)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    sqlx::query(
        "update platform.tenant set locales = array(select distinct unnest(locales || $2::text)), default_locale = $2
         where id = $1",
    )
    .bind(current.tenant.id)
    .bind(&l.default_locale)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
