//! Ruoli personalizzabili: permessi `<risorsa>.<azione>` scelti dall'ente e un limite (tutto l'ente,
//! una sezione, un gruppo, le persone che segue). Le assegnazioni hanno date e, per i ruoli limitati a
//! una sezione o a un gruppo, quale: una delega temporanea è un'assegnazione con la data di fine.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update as save};
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, RoleAssignment, RolePolicy};
use crate::permissions::{CATALOG, LIMITED};
use crate::support::time::from_naive;

const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";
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
            "current_date >= a.valid_from and (a.valid_to is null or current_date <= a.valid_to)"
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
pub async fn list(current: CurrentAccount) -> Result<Json<Roles>, AppError> {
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
pub async fn get(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<RoleDetail>, AppError> {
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
         where ra.role_id = $2 and (ra.valid_to is null or ra.valid_to >= current_date)
         order by 3, ra.valid_from"
    ))
    .bind(locale)
    .bind(id)
    .all()
    .await?;
    Ok(Json(RoleDetail { role, holders }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RoleInput {
    pub key: String,
    /// Nella lingua dell'ente.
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
    if name.is_empty() {
        return Err(AppError::NameRequired);
    }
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
pub async fn create(
    current: CurrentAccount,
    Json(input): Json<RoleInput>,
) -> Result<(StatusCode, Json<RoleSaved>), AppError> {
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
    Ok((StatusCode::CREATED, Json(RoleSaved { id })))
}

/// Modifica nome e permessi di un ruolo (non il ruolo di sistema). Permesso `role.manage`.
#[utoipa::path(put, path = "/roles/{role}", tag = "roles", params(("role" = Uuid, Path)),
    request_body = RoleInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "Come nella creazione; `role.system` per il ruolo di sistema"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<RoleInput>,
) -> Result<StatusCode, AppError> {
    let (key, name) = validate_role(&input)?;
    current.authorize(RolePolicy::manage, ()).await?;
    let mut role = models::Role::find(id).await?.ok_or(AppError::NotFound)?;
    if role.is_system {
        return Err(AppError::RoleSystem);
    }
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
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Assegnazioni ─────────────────────────

const SCOPE_NAME: &str = "coalesce(
        (select coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') from section s
         where s.tenant_id = ra.tenant_id and s.id = ra.section_id),
        (select coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') from standing_group g
         where g.tenant_id = ra.tenant_id and g.id = ra.standing_group_id))";

#[derive(Serialize, utoipa::ToSchema)]
pub struct AccountInfo {
    pub id: Uuid,
    pub email: String,
    /// `invited`, `active`, `disabled`.
    pub status: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Assignment {
    pub id: Uuid,
    pub role_id: Uuid,
    pub role_name: String,
    /// La sezione o il gruppo, per i ruoli limitati a una sezione o a un gruppo.
    pub scope_name: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
    /// Vale oggi.
    pub active: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Access {
    pub account: Option<AccountInfo>,
    pub assignments: Vec<Assignment>,
}

/// Account e ruoli di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/access", tag = "roles", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Access), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn access(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Access>, AppError> {
    current
        .authorize(models::PersonPolicy::view_any, ())
        .await?;
    let account = models::Account::query()
        .filter(models::Account::person_id.eq(person))
        .first()
        .await?
        .map(|a| AccountInfo {
            id: a.id,
            email: a.email,
            status: a.status,
        });
    // SQL: nomi del ruolo e dell'ambito dai jsonb i18n, date nel contratto
    let assignments = match &account {
        Some(a) => crate::sql::query_built(&format!(
            "select ra.id, ra.role_id,
                    (select {NAME} from role r where r.tenant_id = ra.tenant_id and r.id = ra.role_id) as role_name,
                    {SCOPE_NAME} as scope_name, ra.valid_from, ra.valid_to, ra.note,
                    current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to) as active
             from role_assignment ra where ra.account_id = $2
             order by 8 desc, ra.valid_from desc"
        ))
        .bind(&current.tenant.default_locale)
        .bind(a.id).all()
        .await?,
        None => vec![],
    };
    Ok(Json(Access {
        account,
        assignments,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewAssignment {
    pub account_id: Uuid,
    pub role_id: Uuid,
    /// Solo per un ruolo limitato a una sezione.
    pub section_id: Option<Uuid>,
    /// Solo per un ruolo limitato a un gruppo.
    pub standing_group_id: Option<Uuid>,
    /// Predefinito: oggi.
    pub valid_from: Option<NaiveDate>,
    /// Con la data di fine è una delega temporanea: dal giorno dopo non vale più.
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
}

/// Assegna un ruolo a un account. Permesso `role.manage`.
#[utoipa::path(post, path = "/role-assignments", tag = "roles", request_body = NewAssignment,
    security(("session" = [])),
    responses((status = 201, body = RoleSaved),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`, `role.scope_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: account, ruolo o ambito inesistenti")))]
pub async fn assign(
    current: CurrentAccount,
    Json(a): Json<NewAssignment>,
) -> Result<(StatusCode, Json<RoleSaved>), AppError> {
    let from = a.valid_from.unwrap_or_else(crate::tenancy::today_offline);
    if a.valid_to.is_some_and(|to| to < from) {
        return Err(AppError::DatesInvalid);
    }
    current.authorize(RolePolicy::manage, ()).await?;
    let reach = models::Role::find(a.role_id)
        .await?
        .ok_or(AppError::NotFound)?
        .reach;
    let scope_ok = match reach.as_str() {
        "section" => a.section_id.is_some() && a.standing_group_id.is_none(),
        "group" => a.standing_group_id.is_some() && a.section_id.is_none(),
        _ => a.section_id.is_none() && a.standing_group_id.is_none(),
    };
    if !scope_ok {
        return Err(AppError::ScopeInvalid);
    }
    let note = a.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let id = create!(RoleAssignment {
        account_id: a.account_id,
        role_id: a.role_id,
        section_id: a.section_id,
        standing_group_id: a.standing_group_id,
        valid_from: from_naive(from),
        valid_to: a.valid_to.map(from_naive),
        note,
    })
    .await
    .map_err(|e| match crate::sql::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    events::emit(
        "role.assigned",
        "role_assignment",
        id,
        json!({"account_id": a.account_id, "role_id": a.role_id}),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(RoleSaved { id })))
}

/// Toglie un ruolo da oggi: l'assegnazione resta nello storico con la data di fine (o sparisce se
/// non era ancora cominciata). L'ultimo amministratore non si toglie. Permesso `role.manage`.
#[utoipa::path(post, path = "/role-assignments/{role_assignment}/end", tag = "roles", params(("role_assignment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"),
              (status = 400, body = ErrorBody, description = "`role.last_admin`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(RolePolicy::manage, ()).await?;
    // le assegnazioni del ruolo admin si contano bloccandole: due rimozioni insieme non lasciano l'ente senza
    // SQL: CTE con `for update` sulle assegnazioni dell'admin
    let last_admin: bool = crate::sql::query(
        "with admins as (
             select ra.id from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where r.is_system and r.key = 'admin' and num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
               and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)
             for update of ra)
         select $1 in (select id from admins) and (select count(*) from admins) = 1",
    )
    .bind(id).scalar_one()
    .await?;
    if last_admin {
        return Err(AppError::LastAdmin);
    }
    let assignment = RoleAssignment::query()
        .filter(RoleAssignment::id.eq(id))
        .filter(db::raw!("valid_to is null or valid_to >= current_date"))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    // cominciata: resta nello storico, finita ieri; non ancora cominciata: sparisce
    let ended = RoleAssignment::query()
        .filter(RoleAssignment::id.eq(id))
        .filter(db::raw!("valid_from < current_date"))
        .update_values(values! { valid_to: db::raw!("current_date - 1") })
        .await?;
    if ended == 0 {
        assignment.delete().await?;
    }
    events::emit("role.unassigned", "role_assignment", id, json!({})).await?;
    Ok(StatusCode::NO_CONTENT)
}
