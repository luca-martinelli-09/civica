//! Spazi con gerarchia e occupazione unica (analisi §5.8): aule, campi, sale, la palestra intera e
//! le sue metà. Ogni uso dello spazio (lezione, prenotazione, evento, chiusura) passa da
//! `occupy`, che scrive l'occupazione sullo spazio e su tutti i sottospazi: il vincolo di
//! esclusione del database ferma i sovrapposti, così la palestra intera e una metà non si prendono
//! insieme mentre le due metà sì.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Space {
    pub id: Uuid,
    pub section_id: Uuid,
    pub parent_space_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub capacity: Option<i32>,
    pub active: bool,
    /// Tipologia, stato di prenotazione e tag (si cambiano nelle impostazioni di prenotazione).
    pub kind: String,
    pub booking_status: String,
    pub tags: Vec<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SpaceInput {
    pub section_id: Uuid,
    pub parent_space_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub capacity: Option<i32>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

/// Spazi dell'ente, in ordine di nome. Permesso `person.read`.
#[utoipa::path(get, path = "/spaces", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Space>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Space>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select id, section_id, parent_space_id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name,
                capacity, active, kind, booking_status, tags
         from space order by 5",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

fn check(s: &SpaceInput) -> Result<String, AppError> {
    let code = s.code.trim().to_lowercase();
    let code_ok = !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !code_ok || s.name.trim().is_empty() || s.capacity.is_some_and(|c| c <= 0) {
        return Err(AppError::SpaceInvalid("codice, nome e capienza".into()));
    }
    Ok(code)
}

fn map_db(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// Nuovo spazio, anche dentro un altro. Permesso `structure.manage`.
#[utoipa::path(post, path = "/spaces", tag = "structure", request_body = SpaceInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody, description = "`space.invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(s): Json<SpaceInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let code = check(&s)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into space (section_id, parent_space_id, code, name_i18n, capacity, active)
         values ($1, $2, $3, jsonb_build_object($4::text, $5::text), $6, $7) returning id",
    )
    .bind(s.section_id)
    .bind(s.parent_space_id)
    .bind(&code)
    .bind(&current.tenant.default_locale)
    .bind(s.name.trim())
    .bind(s.capacity)
    .bind(s.active)
    .fetch_one(&mut *tx)
    .await
    .map_err(map_db)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Modifica uno spazio; uno spazio non può stare dentro sé stesso o un suo sottospazio. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/spaces/{id}", tag = "structure", params(("id" = Uuid, Path)), request_body = SpaceInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid`"), (status = 404, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<SpaceInput>,
) -> Result<StatusCode, AppError> {
    let code = check(&s)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    if let Some(parent) = s.parent_space_id
        && within(&mut tx, id).await?.contains(&parent)
    {
        return Err(AppError::SpaceInvalid(
            "uno spazio non sta dentro sé stesso".into(),
        ));
    }
    let done = sqlx::query(
        "update space set section_id = $2, parent_space_id = $3, code = $4,
                name_i18n = name_i18n || jsonb_build_object($5::text, $6::text), capacity = $7, active = $8
         where id = $1",
    )
    .bind(id)
    .bind(s.section_id)
    .bind(s.parent_space_id)
    .bind(&code)
    .bind(&current.tenant.default_locale)
    .bind(s.name.trim())
    .bind(s.capacity)
    .bind(s.active)
    .execute(&mut *tx)
    .await
    .map_err(map_db)?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Lo spazio e tutti i suoi sottospazi.
async fn within(conn: &mut PgConnection, space: Uuid) -> Result<Vec<Uuid>, AppError> {
    Ok(sqlx::query_scalar(
        "with recursive d(id) as (select $1::uuid union select s.id from space s join d on s.parent_space_id = d.id)
         select id from d",
    )
    .bind(space)
    .fetch_all(conn)
    .await?)
}

/// Occupa uno spazio (e i suoi sottospazi) per un periodo; `space.busy` se è già preso.
pub(crate) async fn occupy(
    conn: &mut PgConnection,
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    source: &str,
    source_id: Uuid,
) -> Result<(), AppError> {
    if to <= from {
        return Err(AppError::SpaceInvalid("la fine viene dopo l'inizio".into()));
    }
    let spaces = within(&mut *conn, space).await?;
    sqlx::query(
        "insert into space_occupation (space_id, period, source, source_id, origin_space_id)
         select unnest($1::uuid[]), tstzrange($2, $3), $4, $5, $6",
    )
    .bind(&spaces)
    .bind(from)
    .bind(to)
    .bind(source)
    .bind(source_id)
    .bind(space)
    .execute(conn)
    .await
    .map_err(|e| match &e {
        // esclusione violata: lo spazio, o un suo sottospazio, è già occupato
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23P01") => AppError::SpaceBusy,
        _ => e.into(),
    })?;
    Ok(())
}

/// Occupa uno spazio condiviso per un orario: una riga sola per spazio e orario, che le altre
/// prenotazioni dello stesso orario riusano; `space.busy` se lo occupa altro (lezione, chiusura,
/// lo spazio che lo contiene).
pub(crate) async fn share(
    conn: &mut PgConnection,
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    let spaces = within(&mut *conn, space).await?;
    // il vincolo di esclusione con `do nothing` salta le righe già presenti, nostre o di altri
    sqlx::query(
        "insert into space_occupation (space_id, period, source, source_id, origin_space_id)
         select unnest($1::uuid[]), tstzrange($2, $3), 'shared', $4, $4
         on conflict do nothing",
    )
    .bind(&spaces)
    .bind(from)
    .bind(to)
    .bind(space)
    .execute(&mut *conn)
    .await?;
    let ours: i64 = sqlx::query_scalar(
        "select count(*) from space_occupation
         where space_id = any($1) and source = 'shared' and source_id = $2 and period = tstzrange($3, $4)",
    )
    .bind(&spaces)
    .bind(space)
    .bind(from)
    .bind(to)
    .fetch_one(conn)
    .await?;
    if ours < spaces.len() as i64 {
        return Err(AppError::SpaceBusy);
    }
    Ok(())
}

/// Libera i turni condivisi del periodo in cui non resta nessuna prenotazione attiva.
pub(crate) async fn unshare(
    conn: &mut PgConnection,
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    // lo stesso lucchetto di chi prenota (booking_flow::place): una prenotazione che nasce insieme
    // trova la riga condivisa già presente e non la rifà; senza lucchetto qui la si toglierebbe
    sqlx::query("select 1 from space where id = $1 for update")
        .bind(space)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "delete from space_occupation o
         where o.source = 'shared' and o.source_id = $1 and o.period && tstzrange($2, $3)
           and not exists (select 1 from booking b where b.space_id = $1 and b.status in ('held', 'pending', 'confirmed')
                                                      and tstzrange(b.starts_at, b.ends_at) && o.period)",
    )
    .bind(space)
    .bind(from)
    .bind(to)
    .execute(conn)
    .await?;
    Ok(())
}

/// Libera ciò che un'origine occupava (lezione spostata, prenotazione annullata, chiusura tolta).
pub(crate) async fn release(
    conn: &mut PgConnection,
    source: &str,
    source_id: Uuid,
) -> Result<(), AppError> {
    sqlx::query("delete from space_occupation where source = $1 and source_id = $2")
        .bind(source)
        .bind(source_id)
        .execute(conn)
        .await?;
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ClosureInput {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub reason: String,
}

/// Chiude uno spazio (e i sottospazi) per un periodo: festività, manutenzione, uso del Comune.
/// Permesso `structure.manage`.
#[utoipa::path(post, path = "/spaces/{id}/closures", tag = "structure", params(("id" = Uuid, Path)),
    request_body = ClosureInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 409, body = ErrorBody, description = "`space.busy`"),
              (status = 400, body = ErrorBody, description = "`space.invalid`")))]
pub async fn close(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Json(c): Json<ClosureInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if c.reason.trim().is_empty() {
        return Err(AppError::SpaceInvalid("motivo della chiusura".into()));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into space_closure (space_id, period, reason, created_by_account_id)
         values ($1, tstzrange($2, $3), $4, $5) returning id",
    )
    .bind(space)
    .bind(c.starts_at)
    .bind(c.ends_at)
    .bind(c.reason.trim())
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        sqlx::Error::Database(db) if db.is_check_violation() => {
            AppError::SpaceInvalid("la fine viene dopo l'inizio".into())
        }
        _ => e.into(),
    })?;
    occupy(&mut tx, space, c.starts_at, c.ends_at, "closure", id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Toglie una chiusura e libera lo spazio. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/space-closures/{id}", tag = "structure", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn reopen(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    release(&mut tx, "closure", id).await?;
    let done = sqlx::query("delete from space_closure where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct WindowQuery {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Occupation {
    pub source: String,
    pub source_id: Uuid,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// Lo spazio richiesto: diverso da questo se l'occupazione viene da uno spazio che lo contiene.
    pub origin_space_id: Uuid,
    pub origin_space_name: String,
    /// Il motivo, per le chiusure.
    pub label: Option<String>,
}

/// Occupazioni di uno spazio in un intervallo, comprese quelle dello spazio che lo contiene e
/// delle sue parti. Permesso `person.read`.
#[utoipa::path(get, path = "/spaces/{id}/occupations", tag = "structure", params(("id" = Uuid, Path), WindowQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Occupation>)))]
pub async fn occupations(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(q): Query<WindowQuery>,
) -> Result<Json<Vec<Occupation>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let spaces = within(&mut tx, space).await?;
    // una sola riga per occupazione: quella della palestra intera c'è su ognuna delle sue metà
    let rows = sqlx::query_as(
        "select * from (
           select distinct on (o.source, o.source_id, o.period) o.source, o.source_id, lower(o.period) as starts_at,
                  upper(o.period) as ends_at, o.origin_space_id,
                  coalesce(s.name_i18n ->> $4, s.name_i18n ->> 'it') as origin_space_name,
                  (select c.reason from space_closure c where o.source = 'closure' and c.id = o.source_id) as label
           from space_occupation o join space s on s.tenant_id = o.tenant_id and s.id = o.origin_space_id
           where o.space_id = any($1) and o.period && tstzrange($2, $3)
           order by o.source, o.source_id, o.period) x
         order by starts_at, origin_space_name",
    )
    .bind(&spaces)
    .bind(q.from)
    .bind(q.to)
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}
