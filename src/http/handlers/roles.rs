//! Ruoli personalizzabili: permessi `<risorsa>.<azione>` scelti dall'ente e un limite (tutto l'ente,
//! una sezione, un gruppo, le persone che segue). Le assegnazioni hanno date e, per i ruoli limitati a
//! una sezione o a un gruppo, quale: una delega temporanea è un'assegnazione con la data di fine.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::db::{self, col, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, RolePolicy};
use crate::permissions::{CATALOG, LIMITED};
use crate::sql::Fetch as _;

pub(crate) const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";
const REACHES: [&str; 4] = ["all", "section", "group", "own"];

#[derive(Serialize, utoipa::ToSchema)]
pub struct Role {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    /// Il ruolo di sistema `admin` ha tutti i permessi e non si modifica.
    pub is_system: bool,
    /// `all`, `section`, `group` (quale si sceglie assegnandolo) o `own` (le persone che segue).
    pub reach: String,
    pub permissions: Vec<String>,
    /// Assegnazioni in corso.
    pub holders: i64,
}

/// Ambito possibile di un'assegnazione: una sezione o un gruppo.
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Scope {
    /// `section` o `group`.
    pub kind: String,
    pub id: Uuid,
    pub name: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Roles {
    /// Permessi che si possono dare a un ruolo.
    pub permissions: Vec<String>,
    /// Quelli che si possono dare anche a un ruolo limitato.
    pub limited_permissions: Vec<String>,
    pub roles: Vec<Role>,
    pub scopes: Vec<Scope>,
}

#[derive(db::FromRow)]
struct RoleRow {
    id: Uuid,
    key: String,
    name: String,
    is_system: bool,
    reach: String,
    holders: i64,
}

/// I ruoli (tutti o uno), di sistema prima, con i permessi e quante assegnazioni sono in corso.
async fn roles(locale: &str, only: Option<Uuid>) -> Result<Vec<Role>, AppError> {
    let holders = db::table("role_assignment as a")
        .select([col("*").count()])
        .filter(col("a.role_id").eq(col("r.id")))
        .filter(db::raw!(
            "(now() at time zone 'Europe/Rome')::date >= a.valid_from and (a.valid_to is null or (now() at time zone 'Europe/Rome')::date <= a.valid_to)"
        ));
    let rows: Vec<RoleRow> = db::table("role as r")
        .select(["r.id", "r.key"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["r.is_system", "r.reach"])
        .add_select([holders.alias("holders")])
        .when_some(only, |q, id| q.filter(col("r.id").eq(id)))
        .order_by(db::raw!("not r.is_system"))
        .order_by("name")
        .get()
        .await?;
    let permissions: Vec<(Uuid, String)> = db::table("role_permission")
        .select(["role_id", "permission"])
        .when_some(only, |q, id| q.filter(col("role_id").eq(id)))
        .order_by("permission")
        .get()
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| Role {
            permissions: permissions
                .iter()
                .filter(|(role, _)| *role == r.id)
                .map(|(_, p)| p.clone())
                .collect(),
            id: r.id,
            key: r.key,
            name: r.name,
            is_system: r.is_system,
            reach: r.reach,
            holders: r.holders,
        })
        .collect())
}

/// Ruoli dell'ente, permessi disponibili e ambiti. Permesso `role.manage`.
#[utoipa::path(get, path = "/roles", tag = "roles", security(("session" = [])),
    responses((status = 200, body = Roles), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Roles>> {
    current.authorize(RolePolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    let roles = roles(locale, None).await?;
    let scope = |kind: &str, table: &str| {
        db::table(table)
            .select([db::raw!("{kind}::text").alias("kind")])
            .add_select(["id"])
            .add_select([models::name_in(locale).alias("name")])
            .filter(col("active").eq(true))
    };
    let scopes = db::union_all([
        scope("section", "section"),
        scope("group", "standing_group"),
    ])
    .order_by(col("kind").desc())
    .order_by("name")
    .get()
    .await?;
    Ok(Json(Roles {
        permissions: CATALOG.iter().map(|p| (*p).to_owned()).collect(),
        limited_permissions: LIMITED.iter().map(|p| (*p).to_owned()).collect(),
        roles,
        scopes,
    }))
}

/// Chi ha il ruolo, oggi o da una data futura.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Holder {
    /// L'assegnazione.
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub scope_name: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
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
    let role = roles(locale, Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or(AppError::NotFound)?;
    // SQL: join con account e persona, nome dell'ambito dai jsonb i18n, date nel contratto
    let holders = crate::sql::query_built(&format!(
        "select ra.id, p.id as person_id, p.last_name || ' ' || p.first_name as person_name,
                {SCOPE_NAME} as scope_name, ra.valid_from, ra.valid_to, ra.note
         from role_assignment ra
         join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id
         join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         where ra.role_id = $2 and (ra.valid_to is null or ra.valid_to >= (now() at time zone 'Europe/Rome')::date)
         order by 3, ra.valid_from"
    ))
    .bind(locale)
    .bind(id)
    .all()
    .await?;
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

async fn set_permissions(role: Uuid, permissions: &[String]) -> Result<(), AppError> {
    db::table("role_permission")
        .filter(col("role_id").eq(role))
        .delete()
        .await?;
    if !permissions.is_empty() {
        let rows: Vec<_> = permissions
            .iter()
            .map(|p| values! { role_id: role, permission: p.as_str() })
            .collect();
        db::table("role_permission").insert_or_ignore(rows).await?;
    }
    Ok(())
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
    let id = create!(models::Role {
        key,
        name_i18n: json!({ current.tenant.default_locale.as_str(): name }),
        reach: &input.reach,
    })
    .await
    .map_err(code_taken)?
    .id;
    set_permissions(id, &input.permissions).await?;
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
    set_permissions(id, &input.permissions).await?;
    events::emit(
        "role.updated",
        "role",
        id,
        json!({"permissions": input.permissions, "reach": input.reach}),
    )
    .await?;
    Ok(NoContent)
}

pub(crate) const SCOPE_NAME: &str = "coalesce(
        (select coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') from section s
         where s.tenant_id = ra.tenant_id and s.id = ra.section_id),
        (select coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') from standing_group g
         where g.tenant_id = ra.tenant_id and g.id = ra.standing_group_id))";
