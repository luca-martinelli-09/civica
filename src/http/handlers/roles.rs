//! Ruoli personalizzabili: permessi `<risorsa>.<azione>` scelti dall'ente e un limite (tutto l'ente,
//! una sezione, un gruppo, le persone che segue). Le assegnazioni hanno date e, per i ruoli limitati a
//! una sezione o a un gruppo, quale: una delega temporanea è un'assegnazione con la data di fine.

use crate::actions::removals;
use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::data::roles::{self as data, Holder, Role, Scope};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, RolePolicy};
use crate::permissions::{CATALOG, LIMITED};

const REACHES: [&str; 4] = ["all", "section", "group", "own"];

#[derive(Serialize, utoipa::ToSchema)]
pub struct Roles {
    /// Permessi che si possono dare a un ruolo.
    pub permissions: Vec<String>,
    /// Quelli che si possono dare anche a un ruolo limitato.
    pub limited_permissions: Vec<String>,
    pub roles: Vec<Role>,
    pub scopes: Vec<Scope>,
}

/// Ruoli dell'ente, permessi disponibili e ambiti. Permesso `role.manage`.
#[utoipa::path(get, path = "/roles", tag = "roles", security(("session" = [])),
    responses((status = 200, body = Roles), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Roles>> {
    current.authorize(RolePolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    let roles = data::roles(locale, None).await?;
    let scopes = data::scopes(locale).await?;
    Ok(Json(Roles {
        permissions: CATALOG.iter().map(|p| (*p).to_owned()).collect(),
        limited_permissions: LIMITED.iter().map(|p| (*p).to_owned()).collect(),
        roles,
        scopes,
    }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RoleDetail {
    pub role: Role,
    pub holders: Vec<Holder>,
}

/// Un ruolo con chi lo ha. Permesso `role.manage`.
#[utoipa::path(get, path = "/roles/{role}", tag = "roles", params(("role" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = RoleDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<RoleDetail>> {
    current.authorize(RolePolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    let role = data::roles(locale, Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or(AppError::NotFound)?;
    let holders = data::holders(locale, id).await?;
    Ok(Json(RoleDetail { role, holders }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RoleInput {
    pub key: String,
    /// Nella lingua dell'ente.
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    /// Predefinito: `all`.
    #[serde(default = "reach_all")]
    pub reach: String,
    pub permissions: Vec<String>,
}

fn reach_all() -> String {
    "all".into()
}

fn validate_role(r: &RoleInput) -> Result<(String, String), AppError> {
    let key = r.key.trim().to_lowercase();
    let ok = !key.is_empty()
        && key.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok || key == "admin" {
        return Err(AppError::CodeInvalid);
    }
    let name = r.name.trim();
    if r.permissions.iter().any(|p| !CATALOG.contains(&p.as_str())) {
        return Err(AppError::PermissionUnknown);
    }
    if !REACHES.contains(&r.reach.as_str()) {
        return Err(AppError::ScopeInvalid);
    }
    if r.reach != "all" && r.permissions.iter().any(|p| !LIMITED.contains(&p.as_str())) {
        return Err(AppError::ReachPermission);
    }
    Ok((key, name.to_owned()))
}

fn code_taken(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RoleSaved {
    pub id: Uuid,
}

/// Nuovo ruolo. Permesso `role.manage`.
#[utoipa::path(post, path = "/roles", tag = "roles", request_body = RoleInput, security(("session" = [])),
    responses((status = 201, body = RoleSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `role.permission_unknown`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<RoleInput>,
) -> laravel::Result<Created<RoleSaved>> {
    let (key, name) = validate_role(&input)?;
    current.authorize(RolePolicy::manage, ()).await?;
    let given: Vec<&str> = input.permissions.iter().map(String::as_str).collect();
    crate::permissions::may_give(current.id, &given).await?;
    let id = create!(models::Role {
        key,
        name_i18n: json!({ current.tenant.default_locale.as_str(): name }),
        reach: &input.reach,
    })
    .await
    .map_err(code_taken)?
    .id;
    data::set_permissions(id, &input.permissions).await?;
    events::emit(
        "role.created",
        "role",
        id,
        json!({"permissions": input.permissions, "reach": input.reach}),
    )
    .await?;
    Ok(Created(RoleSaved { id }))
}

/// Modifica nome e permessi di un ruolo (non il ruolo di sistema). Permesso `role.manage`.
#[utoipa::path(put, path = "/roles/{role}", tag = "roles", params(("role" = Uuid, Path)),
    request_body = RoleInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "Come nella creazione; `role.system` per il ruolo di sistema"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut role: models::Role,
    Valid(input): Valid<RoleInput>,
) -> laravel::Result<NoContent> {
    let (key, name) = validate_role(&input)?;
    current.authorize(RolePolicy::manage, ()).await?;
    if role.is_system {
        return Err(AppError::RoleSystem.into());
    }
    let id = role.id;
    let had: Vec<String> = laravel::db::table("role_permission")
        .filter(laravel::db::col("role_id").eq(id))
        .pluck("permission")
        .await?;
    // chi salva un ruolo può non avere i permessi che c'erano già, ma non ne aggiunge; se cambia la
    // portata conta tutto l'elenco
    let given: Vec<&str> = input
        .permissions
        .iter()
        .filter(|p| input.reach != role.reach || !had.contains(p))
        .map(String::as_str)
        .collect();
    crate::permissions::may_give(current.id, &given).await?;
    let mut name_i18n = role.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), name.into());
    }
    save!(role {
        key,
        name_i18n,
        reach: &input.reach,
    })
    .await
    .map_err(code_taken)?;
    data::set_permissions(id, &input.permissions).await?;
    events::emit(
        "role.updated",
        "role",
        id,
        json!({"permissions": input.permissions, "reach": input.reach}),
    )
    .await?;
    Ok(NoContent)
}

/// Elimina un ruolo mai assegnato; quello di sistema no. Permesso `role.manage`.
#[utoipa::path(delete, path = "/roles/{role}", tag = "roles", params(("role" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 400, body = ErrorBody, description = "`role.system`"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`role.in_use`")))]
pub async fn destroy(current: CurrentAccount, role: models::Role) -> laravel::Result<NoContent> {
    current.authorize(RolePolicy::manage, ()).await?;
    if role.is_system {
        return Err(AppError::RoleSystem.into());
    }
    removals::refuse_if(data::named(&role.key).await?, "role.in_use")?;
    removals::remove("role", role.id, "role.in_use").await?;
    events::emit("role.deleted", "role", role.id, json!({})).await?;
    Ok(NoContent)
}
