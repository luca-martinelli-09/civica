//! Tipi di consenso dell'ente: i cinque di sempre (rinominabili, archiviabili) e quelli aggiunti.
//! Non si cancellano: un tipo che non si chiede più si archivia.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};

use crate::actions::consent_kinds::{ConsentKind, all, is_builtin};
use crate::actions::custom_fields::{i18n, valid_code};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::NoticePolicy;
use crate::sql::Fetch as _;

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
    // SQL: il nome in jsonb
    crate::sql::query("insert into consent_kind (code, name_i18n, required) values ($1, $2, $3)")
        .bind(&code)
        .bind(i18n(&current.tenant.default_locale, name))
        .bind(input.required)
        .exec()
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
    // SQL: `on conflict` e l'archiviazione che tiene la data della prima volta
    let sql = if builtin {
        "insert into consent_kind (code, name_i18n, required, archived_at)
         values ($1, $2, $3, case when $4 then (now() at time zone 'utc') end)
         on conflict (tenant_id, code) do update set name_i18n = excluded.name_i18n,
             required = excluded.required,
             archived_at = case when $4 then coalesce(consent_kind.archived_at, excluded.archived_at) end"
    } else {
        "update consent_kind set name_i18n = $2, required = $3,
             archived_at = case when $4 then coalesce(archived_at, (now() at time zone 'utc')) end
         where code = $1"
    };
    let touched = crate::sql::query(sql)
        .bind(&code)
        .bind(name)
        .bind(change.required)
        .bind(change.archived)
        .exec()
        .await?;
    if touched == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
