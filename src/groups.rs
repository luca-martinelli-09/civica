//! Gruppi stabili (analisi §5.5): organico della banda, coro, gruppo volontari. Chi ne fa parte
//! ha una posizione presa da un elenco di opzioni (sezioni strumentali, voci, ruoli) e un periodo;
//! un passaggio di gruppo o di posizione chiude il periodo e ne apre uno nuovo, e lo storico resta.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, PERSON_WRITE, STRUCTURE_MANAGE};

const NAME: &str = "coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it', (select value from jsonb_each_text(g.name_i18n) limit 1))";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StandingGroup {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub section_id: Uuid,
    /// Elenco di opzioni con le posizioni; assente = senza posizioni.
    pub position_list_id: Option<Uuid>,
    pub active: bool,
    /// Persone che ne fanno parte oggi.
    pub members: i64,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GroupInput {
    pub code: String,
    pub name: String,
    pub section_id: Uuid,
    pub position_list_id: Option<Uuid>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

fn check(g: &GroupInput) -> Result<String, AppError> {
    let code = g.code.trim().to_lowercase();
    let ok = !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    if g.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    Ok(code)
}

fn db_error(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// Gruppi stabili, con quanti ne fanno parte oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/standing-groups", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<StandingGroup>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<StandingGroup>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "select g.id, g.code, {NAME} as name, g.section_id, g.position_list_id, g.active,
                (select count(*) from standing_group_membership m where m.tenant_id = g.tenant_id
                   and m.standing_group_id = g.id and m.valid_to is null) as members
         from standing_group g order by not g.active, name"
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Nuovo gruppo stabile. Permesso `structure.manage`.
#[utoipa::path(post, path = "/standing-groups", tag = "structure", request_body = GroupInput,
    security(("session" = [])),
    responses((status = 201, body = Saved), (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(g): Json<GroupInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let code = check(&g)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into standing_group (code, name_i18n, section_id, position_list_id, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(g.name.trim())
    .bind(g.section_id)
    .bind(g.position_list_id)
    .bind(g.active)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica un gruppo stabile. Permesso `structure.manage`.
#[utoipa::path(put, path = "/standing-groups/{id}", tag = "structure", params(("id" = Uuid, Path)),
    request_body = GroupInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(g): Json<GroupInput>,
) -> Result<StatusCode, AppError> {
    let code = check(&g)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let done = sqlx::query(
        "update standing_group set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                section_id = $5, position_list_id = $6, active = $7 where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(g.name.trim())
    .bind(g.section_id)
    .bind(g.position_list_id)
    .bind(g.active)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct GroupMember {
    pub id: Uuid,
    pub standing_group_id: Uuid,
    pub group_name: String,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// Codice della posizione nell'elenco del gruppo.
    pub position: Option<String>,
    /// Etichetta della posizione.
    pub position_label: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
}

const MEMBER_SELECT: &str = "select m.id, m.standing_group_id,
        coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') as group_name, m.person_id, p.first_name, p.last_name,
        m.position,
        (select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
         where i.tenant_id = g.tenant_id and i.option_list_id = g.position_list_id and i.code = m.position) as position_label,
        m.valid_from, m.valid_to
     from standing_group_membership m
     join standing_group g on g.tenant_id = m.tenant_id and g.id = m.standing_group_id
     join person p on p.tenant_id = m.tenant_id and p.id = m.person_id";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct MembersQuery {
    /// Anche i periodi chiusi (lo storico).
    #[serde(default)]
    pub history: bool,
}

/// Chi fa parte del gruppo (o tutto lo storico), per posizione e cognome. Permesso `person.read`.
#[utoipa::path(get, path = "/standing-groups/{id}/members", tag = "structure", params(("id" = Uuid, Path), MembersQuery),
    security(("session" = [])), responses((status = 200, body = Vec<GroupMember>)))]
pub async fn members(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(q): Query<MembersQuery>,
) -> Result<Json<Vec<GroupMember>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{MEMBER_SELECT} where m.standing_group_id = $2 and ($3 or m.valid_to is null)
         order by m.valid_to is not null, m.position nulls last, p.last_name, p.first_name, m.valid_from desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(id)
    .bind(q.history)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Gruppi di una persona, con lo storico. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/standing-groups", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<GroupMember>)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<GroupMember>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{MEMBER_SELECT} where m.person_id = $2 order by m.valid_to is not null, m.valid_from desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct JoinInput {
    pub person_id: Uuid,
    pub position: Option<String>,
    /// Assente = oggi.
    pub valid_from: Option<NaiveDate>,
}

/// La posizione, se c'è, deve stare nell'elenco del gruppo.
async fn check_position(
    conn: &mut sqlx::PgConnection,
    group: Uuid,
    position: Option<&str>,
) -> Result<(), AppError> {
    let ok: bool = sqlx::query_scalar(
        "select case when $2::text is null then true
                     else exists (select 1 from standing_group g join option_item i on i.tenant_id = g.tenant_id
                                    and i.option_list_id = g.position_list_id
                                  where g.id = $1 and i.code = $2 and i.active) end",
    )
    .bind(group)
    .bind(position)
    .fetch_one(conn)
    .await?;
    if ok {
        Ok(())
    } else {
        Err(AppError::PositionInvalid)
    }
}

/// Aggiunge una persona al gruppo. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-groups/{id}/members", tag = "structure", params(("id" = Uuid, Path)),
    request_body = JoinInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`group.position_invalid`"),
              (status = 409, body = ErrorBody, description = "`group.already_member`")))]
pub async fn join(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(group): Path<Uuid>,
    Json(j): Json<JoinInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let position = j.position.as_deref().filter(|p| !p.is_empty());
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    check_position(&mut tx, group, position).await?;
    let from = j
        .valid_from
        .unwrap_or(crate::tenancy::today(&mut tx).await?);
    let id = insert(&mut tx, group, j.person_id, position, from).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

async fn insert(
    conn: &mut sqlx::PgConnection,
    group: Uuid,
    person: Uuid,
    position: Option<&str>,
    from: NaiveDate,
) -> Result<Uuid, AppError> {
    sqlx::query_scalar(
        "insert into standing_group_membership (standing_group_id, person_id, position, valid_from)
         values ($1, $2, $3, $4) returning id",
    )
    .bind(group)
    .bind(person)
    .bind(position)
    .bind(from)
    .fetch_one(conn)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::AlreadyInGroup,
        _ => db_error(e),
    })
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ChangeInput {
    /// Gruppo di destinazione (lo stesso per un cambio di sola posizione).
    pub standing_group_id: Uuid,
    pub position: Option<String>,
    /// Giorno del passaggio: il periodo vecchio finisce il giorno prima.
    pub on: NaiveDate,
}

/// Passaggio di gruppo o di posizione: chiude il periodo in corso e ne apre uno nuovo, così lo
/// storico resta. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{id}/change", tag = "structure", params(("id" = Uuid, Path)),
    request_body = ChangeInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`group.position_invalid`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: periodo inesistente o già chiuso")))]
pub async fn change(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<ChangeInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let position = c.position.as_deref().filter(|p| !p.is_empty());
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let (person, from): (Uuid, NaiveDate) = sqlx::query_as(
        "select person_id, valid_from from standing_group_membership where id = $1 and valid_to is null for update",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if c.on <= from {
        return Err(AppError::DatesInvalid);
    }
    check_position(&mut tx, c.standing_group_id, position).await?;
    sqlx::query("update standing_group_membership set valid_to = $2 where id = $1")
        .bind(id)
        .bind(
            c.on.checked_sub_days(Days::new(1))
                .ok_or(AppError::DatesInvalid)?,
        )
        .execute(&mut *tx)
        .await?;
    let new = insert(&mut tx, c.standing_group_id, person, position, c.on).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id: new })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LeaveInput {
    /// Ultimo giorno nel gruppo.
    pub valid_to: NaiveDate,
}

/// Esce dal gruppo: il periodo si chiude e resta nello storico. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{id}/end", tag = "structure", params(("id" = Uuid, Path)),
    request_body = LeaveInput, security(("session" = [])),
    responses((status = 204, description = "Chiuso"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn leave(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(l): Json<LeaveInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let done = sqlx::query(
        "update standing_group_membership set valid_to = $2 where id = $1 and valid_to is null and valid_from <= $2",
    )
    .bind(id)
    .bind(l.valid_to)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
