//! Tipi di consenso dell'ente: i cinque di sempre (rinominabili, archiviabili) e quelli aggiunti.
//! Non si cancellano: un tipo che non si chiede più si archivia.

use crate::actions::removals;
use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};

use crate::actions::consent_kinds::{ConsentKind, all, is_builtin};
use crate::actions::custom_fields::{i18n, valid_code};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::NoticePolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ConsentKindInput {
    #[validate(required.message("consent_kind.invalid"))]
    pub code: String,
    #[validate(required.message("consent_kind.invalid"))]
    pub name: String,
    pub required: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ConsentKindChange {
    /// Vuoto o assente: per un tipo di sempre torna la traduzione, per gli altri non è valido.
    pub name: Option<String>,
    pub required: bool,
    pub archived: bool,
}

/// L'elenco effettivo dei tipi: i cinque di sempre, poi quelli dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/consent-kinds", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<ConsentKind>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ConsentKind>>> {
    current.authorize(NoticePolicy::view_any, ()).await?;
    Ok(Json(all(&current.tenant.default_locale).await?))
}

/// Nuovo tipo di consenso, col nome nella lingua dell'ente. Permesso `structure.manage`.
#[utoipa::path(post, path = "/consent-kinds", tag = "persons", request_body = ConsentKindInput,
    security(("session" = [])),
    responses((status = 201, body = ConsentKind), (status = 400, body = ErrorBody, description = "`consent_kind.invalid`"),
              (status = 409, body = ErrorBody, description = "`consent_kind.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<ConsentKindInput>,
) -> laravel::Result<Created<ConsentKind>> {
    let code = valid_code(&input.code).map_err(|_| AppError::ConsentKindInvalid)?;
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::ConsentKindInvalid.into());
    }
    current.authorize(NoticePolicy::create, ()).await?;
    if is_builtin(&code) {
        return Err(AppError::ConsentKindCodeTaken.into());
    }
    crate::actions::data::consent_kinds::insert(
        &code,
        i18n(&current.tenant.default_locale, name),
        input.required,
    )
    .await
    .map_err(|e| match laravel::db::is_unique_violation(&e) {
        true => AppError::ConsentKindCodeTaken,
        false => e.into(),
    })?;
    Ok(Created(ConsentKind {
        code,
        name: Some(name.into()),
        required: input.required,
        archived: false,
        builtin: false,
    }))
}

/// Rinomina, rende obbligatorio o facoltativo, archivia o rimette in uso un tipo, anche uno di
/// sempre (la sua riga si crea alla prima modifica). Permesso `structure.manage`.
#[utoipa::path(put, path = "/consent-kinds/{code}", tag = "persons", request_body = ConsentKindChange,
    params(("code" = String, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`consent_kind.invalid`"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(code): Params<String>,
    Valid(change): Valid<ConsentKindChange>,
) -> laravel::Result<NoContent> {
    let builtin = is_builtin(&code);
    let name = change
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if name.is_none() && !builtin {
        return Err(AppError::ConsentKindInvalid.into());
    }
    current.authorize(NoticePolicy::create, ()).await?;
    let name = name.map(|n| i18n(&current.tenant.default_locale, n));
    let touched = crate::actions::data::consent_kinds::save(
        &code,
        builtin,
        name,
        change.required,
        change.archived,
    )
    .await?;
    if touched == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Elimina un tipo dell'ente senza informative; i cinque di sempre no. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/consent-kinds/{code}", tag = "persons", params(("code" = String, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`consent_kind.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(code): Params<String>,
) -> laravel::Result<NoContent> {
    current.authorize(NoticePolicy::create, ()).await?;
    let used = is_builtin(&code) || crate::actions::data::consent_kinds::has_notices(&code).await?;
    removals::refuse_if(used, "consent_kind.in_use")?;
    if crate::actions::data::consent_kinds::delete(&code).await? == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
