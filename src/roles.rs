//! Ruoli personalizzabili: permessi `<risorsa>.<azione>` scelti dall'ente e un limite (tutto l'ente,
//! una sezione, un gruppo, le persone che segue). Le assegnazioni hanno date e, per i ruoli limitati a
//! una sezione o a un gruppo, quale: una delega temporanea è un'assegnazione con la data di fine.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::permissions::{CATALOG, LIMITED, PERSON_READ, ROLE_MANAGE};

const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";
const ROLE: &str = "select r.id, r.key, coalesce(r.name_i18n ->> $1, r.name_i18n ->> 'it') as name, r.is_system, r.reach,
        array(select permission from role_permission p where p.tenant_id = r.tenant_id and p.role_id = r.id
              order by permission) as permissions,
        (select count(*) from role_assignment a where a.tenant_id = r.tenant_id and a.role_id = r.id
           and current_date >= a.valid_from and (a.valid_to is null or current_date <= a.valid_to)) as holders
     from role r";
const REACHES: [&str; 4] = ["all", "section", "group", "own"];

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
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
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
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

/// Ruoli dell'ente, permessi disponibili e ambiti. Permesso `role.manage`.
#[utoipa::path(get, path = "/roles", tag = "roles", security(("session" = [])),
    responses((status = 200, body = Roles), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Roles>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ROLE_MANAGE).await?;
    let locale = &current.tenant.default_locale;
    let roles = sqlx::query_as(&format!("{ROLE} order by not r.is_system, 3"))
        .bind(locale)
        .fetch_all(&mut *tx)
        .await?;
    let scopes = sqlx::query_as(&format!(
        "select 'section' as kind, id, {NAME} as name from section where active
         union all
         select 'group', id, {NAME} from standing_group where active
         order by 1 desc, 3"
    ))
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
#[utoipa::path(get, path = "/roles/{id}", tag = "roles", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = RoleDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<RoleDetail>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ROLE_MANAGE).await?;
    let locale = &current.tenant.default_locale;
    let role = sqlx::query_as(&format!("{ROLE} where r.id = $2"))
        .bind(locale)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let holders = sqlx::query_as(&format!(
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
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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

async fn set_permissions(
    conn: &mut PgConnection,
    role: Uuid,
    permissions: &[String],
) -> Result<(), AppError> {
    sqlx::query("delete from role_permission where role_id = $1")
        .bind(role)
        .execute(&mut *conn)
        .await?;
    sqlx::query("insert into role_permission (role_id, permission) select $1, unnest($2::text[]) on conflict do nothing")
        .bind(role)
        .bind(permissions)
        .execute(&mut *conn)
        .await?;
    Ok(())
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(input): Json<RoleInput>,
) -> Result<(StatusCode, Json<RoleSaved>), AppError> {
    let (key, name) = validate_role(&input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ROLE_MANAGE).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into role (key, name_i18n, reach) values ($1, jsonb_build_object($2::text, $3::text), $4) returning id",
    )
    .bind(key)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(&input.reach)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    set_permissions(&mut tx, id, &input.permissions).await?;
    events::emit(
        &mut tx,
        "role.created",
        "role",
        id,
        json!({"permissions": input.permissions, "reach": input.reach}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(RoleSaved { id })))
}

/// Modifica nome e permessi di un ruolo (non il ruolo di sistema). Permesso `role.manage`.
#[utoipa::path(put, path = "/roles/{id}", tag = "roles", params(("id" = Uuid, Path)),
    request_body = RoleInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "Come nella creazione; `role.system` per il ruolo di sistema"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<RoleInput>,
) -> Result<StatusCode, AppError> {
    let (key, name) = validate_role(&input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ROLE_MANAGE).await?;
    let system: bool = sqlx::query_scalar("select is_system from role where id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    if system {
        return Err(AppError::RoleSystem);
    }
    sqlx::query("update role set key = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text), reach = $5 where id = $1")
        .bind(id)
        .bind(key)
        .bind(&current.tenant.default_locale)
        .bind(name)
        .bind(&input.reach)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
            _ => e.into(),
        })?;
    set_permissions(&mut tx, id, &input.permissions).await?;
    events::emit(
        &mut tx,
        "role.updated",
        "role",
        id,
        json!({"permissions": input.permissions, "reach": input.reach}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Assegnazioni ─────────────────────────

const SCOPE_NAME: &str = "coalesce(
        (select coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') from section s
         where s.tenant_id = ra.tenant_id and s.id = ra.section_id),
        (select coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') from standing_group g
         where g.tenant_id = ra.tenant_id and g.id = ra.standing_group_id))";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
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
#[utoipa::path(get, path = "/persons/{id}/access", tag = "roles", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Access), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn access(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Access>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let account: Option<AccountInfo> =
        sqlx::query_as("select id, email, status from account where person_id = $1")
            .bind(person)
            .fetch_optional(&mut *tx)
            .await?;
    let assignments = match &account {
        Some(a) => sqlx::query_as(&format!(
            "select ra.id, ra.role_id,
                    (select {NAME} from role r where r.tenant_id = ra.tenant_id and r.id = ra.role_id) as role_name,
                    {SCOPE_NAME} as scope_name, ra.valid_from, ra.valid_to, ra.note,
                    current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to) as active
             from role_assignment ra where ra.account_id = $2
             order by 8 desc, ra.valid_from desc"
        ))
        .bind(&current.tenant.default_locale)
        .bind(a.id)
        .fetch_all(&mut *tx)
        .await?,
        None => vec![],
    };
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(a): Json<NewAssignment>,
) -> Result<(StatusCode, Json<RoleSaved>), AppError> {
    let from = a.valid_from.unwrap_or_else(crate::tenancy::today_offline);
    if a.valid_to.is_some_and(|to| to < from) {
        return Err(AppError::DatesInvalid);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ROLE_MANAGE).await?;
    let reach: String = sqlx::query_scalar("select reach from role where id = $1")
        .bind(a.role_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let scope_ok = match reach.as_str() {
        "section" => a.section_id.is_some() && a.standing_group_id.is_none(),
        "group" => a.standing_group_id.is_some() && a.section_id.is_none(),
        _ => a.section_id.is_none() && a.standing_group_id.is_none(),
    };
    if !scope_ok {
        return Err(AppError::ScopeInvalid);
    }
    let note = a.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let id: Uuid = sqlx::query_scalar(
        "insert into role_assignment (account_id, role_id, section_id, standing_group_id, valid_from, valid_to, note)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(a.account_id)
    .bind(a.role_id)
    .bind(a.section_id)
    .bind(a.standing_group_id)
    .bind(from)
    .bind(a.valid_to)
    .bind(note)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    events::emit(
        &mut tx,
        "role.assigned",
        "role_assignment",
        id,
        json!({"account_id": a.account_id, "role_id": a.role_id}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(RoleSaved { id })))
}

/// Toglie un ruolo da oggi: l'assegnazione resta nello storico con la data di fine (o sparisce se
/// non era ancora cominciata). L'ultimo amministratore non si toglie. Permesso `role.manage`.
#[utoipa::path(post, path = "/role-assignments/{id}/end", tag = "roles", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"),
              (status = 400, body = ErrorBody, description = "`role.last_admin`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ROLE_MANAGE).await?;
    // le assegnazioni del ruolo admin si contano bloccandole: due rimozioni insieme non lasciano l'ente senza
    let last_admin: bool = sqlx::query_scalar(
        "with admins as (
             select ra.id from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where r.is_system and r.key = 'admin' and num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
               and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)
             for update of ra)
         select $1 in (select id from admins) and (select count(*) from admins) = 1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if last_admin {
        return Err(AppError::LastAdmin);
    }
    let started: Option<bool> = sqlx::query_scalar(
        "select valid_from < current_date from role_assignment
         where id = $1 and (valid_to is null or valid_to >= current_date)",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    match started {
        None => return Err(AppError::NotFound),
        Some(true) => {
            sqlx::query("update role_assignment set valid_to = current_date - 1 where id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        Some(false) => {
            sqlx::query("delete from role_assignment where id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }
    events::emit(&mut tx, "role.unassigned", "role_assignment", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
