//! Spazi con gerarchia e occupazione unica (analisi §5.8): aule, campi, sale, la palestra intera e
//! le sue metà. Ogni uso dello spazio (lezione, prenotazione, evento, chiusura) passa da
//! `occupy`, che scrive l'occupazione sullo spazio e su tutti i sottospazi: il vincolo di
//! esclusione del database ferma i sovrapposti, così la palestra intera e una metà non si prendono
//! insieme mentre le due metà sì.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, SpacePolicy};
use crate::support::time::from_utc;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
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
    #[db(json)]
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
pub async fn list(current: CurrentAccount) -> Result<Json<Vec<Space>>, AppError> {
    current.authorize(SpacePolicy::view_any, ()).await?;
    // i tag (text[]) arrivano come jsonb, che il query builder legge
    let rows = db::table("space")
        .select(["id", "section_id", "parent_space_id", "code"])
        .add_select([models::name_in(&current.tenant.default_locale).alias("name")])
        .add_select(["capacity", "active", "kind", "booking_status"])
        .add_select([db::raw!("to_jsonb(tags)").alias("tags")])
        .order_by("name")
        .get()
        .await?;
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

fn map_db(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// Nuovo spazio, anche dentro un altro. Permesso `structure.manage`.
#[utoipa::path(post, path = "/spaces", tag = "structure", request_body = SpaceInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody, description = "`space.invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create(
    current: CurrentAccount,
    Json(s): Json<SpaceInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    let code = check(&s)?;
    current.authorize(SpacePolicy::manage, ()).await?;
    let id = create!(models::Space {
        section_id: s.section_id,
        parent_space_id: s.parent_space_id,
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): s.name.trim() }),
        capacity: s.capacity,
        active: s.active,
    })
    .await
    .map_err(map_db)?
    .id;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Modifica uno spazio; uno spazio non può stare dentro sé stesso o un suo sottospazio. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/spaces/{space}", tag = "structure", params(("space" = Uuid, Path)), request_body = SpaceInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid`"), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<SpaceInput>,
) -> Result<StatusCode, AppError> {
    let code = check(&s)?;
    current.authorize(SpacePolicy::manage, ()).await?;
    if let Some(parent) = s.parent_space_id
        && within(id).await?.contains(&parent)
    {
        return Err(AppError::SpaceInvalid(
            "uno spazio non sta dentro sé stesso".into(),
        ));
    }
    let (locale, name) = (&current.tenant.default_locale, s.name.trim());
    // il nome nella lingua si fonde con le altre lingue nella stessa istruzione
    let done = models::Space::query()
        .filter(models::Space::id.eq(id))
        .update_values(values! {
            section_id: s.section_id,
            parent_space_id: s.parent_space_id,
            code: code,
            name_i18n: db::raw!("name_i18n || jsonb_build_object({locale}::text, {name}::text)"),
            capacity: s.capacity,
            active: s.active,
        })
        .await
        .map_err(map_db)?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Lo spazio e tutti i suoi sottospazi.
async fn within(space: Uuid) -> Result<Vec<Uuid>, AppError> {
    // SQL: CTE ricorsiva sui sottospazi
    Ok(crate::sql::query(
        "with recursive d(id) as (select $1::uuid union select s.id from space s join d on s.parent_space_id = d.id)
         select id from d",
    )
    .bind(space).scalar_all()
    .await?)
}

/// Occupa uno spazio (e i suoi sottospazi) per un periodo; `space.busy` se è già preso.
pub(crate) async fn occupy(
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    source: &str,
    source_id: Uuid,
) -> Result<(), AppError> {
    if to <= from {
        return Err(AppError::SpaceInvalid("la fine viene dopo l'inizio".into()));
    }
    let spaces = within(space).await?;
    // SQL: una riga per sottospazio da un array (`unnest`) col periodo `tstzrange`, in una sola
    // istruzione che il vincolo di esclusione ferma
    crate::sql::query(
        "insert into space_occupation (space_id, period, source, source_id, origin_space_id)
         select unnest($1::uuid[]), tstzrange($2, $3), $4, $5, $6",
    )
    .bind(&spaces)
    .bind(from)
    .bind(to)
    .bind(source)
    .bind(source_id)
    .bind(space)
    .exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        // esclusione violata: lo spazio, o un suo sottospazio, è già occupato
        Some(db) if db.code().as_deref() == Some("23P01") => AppError::SpaceBusy,
        _ => e.into(),
    })?;
    Ok(())
}

/// Occupa uno spazio condiviso per un orario: una riga sola per spazio e orario, che le altre
/// prenotazioni dello stesso orario riusano; `space.busy` se lo occupa altro (lezione, chiusura,
/// lo spazio che lo contiene).
pub(crate) async fn share(
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    let spaces = within(space).await?;
    // il vincolo di esclusione con `do nothing` salta le righe già presenti, nostre o di altri
    // SQL: `unnest` di un array e `tstzrange`, con `on conflict do nothing` sul vincolo di esclusione
    crate::sql::query(
        "insert into space_occupation (space_id, period, source, source_id, origin_space_id)
         select unnest($1::uuid[]), tstzrange($2, $3), 'shared', $4, $4
         on conflict do nothing",
    )
    .bind(&spaces)
    .bind(from)
    .bind(to)
    .bind(space)
    .exec()
    .await?;
    let (from, to) = (from_utc(from), from_utc(to));
    let ours = db::table("space_occupation")
        .filter(col("space_id").is_in(&spaces))
        .filter(col("source").eq("shared") & col("source_id").eq(space))
        .filter(db::raw!("period = tstzrange({from}, {to})"))
        .count()
        .await?;
    if ours < spaces.len() as u64 {
        return Err(AppError::SpaceBusy);
    }
    Ok(())
}

/// Libera i turni condivisi del periodo in cui non resta nessuna prenotazione attiva.
pub(crate) async fn unshare(
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    // lo stesso lucchetto di chi prenota (booking_flow::place): una prenotazione che nasce insieme
    // trova la riga condivisa già presente e non la rifà; senza lucchetto qui la si toglierebbe
    models::Space::query()
        .filter(models::Space::id.eq(space))
        .lock_for_update()
        .first()
        .await?;
    // SQL: sovrapposizione di periodi `tstzrange` con le prenotazioni attive
    crate::sql::query(
        "delete from space_occupation o
         where o.source = 'shared' and o.source_id = $1 and o.period && tstzrange($2, $3)
           and not exists (select 1 from booking b where b.space_id = $1 and b.status in ('held', 'pending', 'confirmed')
                                                      and tstzrange(b.starts_at, b.ends_at) && o.period)",
    )
    .bind(space)
    .bind(from)
    .bind(to).exec()
    .await?;
    Ok(())
}

/// Libera ciò che un'origine occupava (lezione spostata, prenotazione annullata, chiusura tolta).
pub(crate) async fn release(source: &str, source_id: Uuid) -> Result<(), AppError> {
    db::table("space_occupation")
        .filter(col("source").eq(source) & col("source_id").eq(source_id))
        .delete()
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
#[utoipa::path(post, path = "/spaces/{space}/closures", tag = "structure", params(("space" = Uuid, Path)),
    request_body = ClosureInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 409, body = ErrorBody, description = "`space.busy`"),
              (status = 400, body = ErrorBody, description = "`space.invalid`")))]
pub async fn close(
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Json(c): Json<ClosureInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    if c.reason.trim().is_empty() {
        return Err(AppError::SpaceInvalid("motivo della chiusura".into()));
    }
    current.authorize(SpacePolicy::manage, ()).await?;
    // SQL: il periodo è un `tstzrange`, che i modelli non hanno
    let id: Uuid = crate::sql::query(
        "insert into space_closure (space_id, period, reason, created_by_account_id)
         values ($1, tstzrange($2, $3), $4, $5) returning id",
    )
    .bind(space)
    .bind(c.starts_at)
    .bind(c.ends_at)
    .bind(c.reason.trim())
    .bind(current.id)
    .scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        Some(db) if db.is_check_violation() => {
            AppError::SpaceInvalid("la fine viene dopo l'inizio".into())
        }
        _ => e.into(),
    })?;
    occupy(space, c.starts_at, c.ends_at, "closure", id).await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Toglie una chiusura e libera lo spazio. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/space-closures/{space_closure}", tag = "structure", params(("space_closure" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn reopen(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(SpacePolicy::manage, ()).await?;
    release("closure", id).await?;
    let done = db::table("space_closure")
        .filter(col("id").eq(id))
        .delete()
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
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
#[utoipa::path(get, path = "/spaces/{space}/occupations", tag = "structure", params(("space" = Uuid, Path), WindowQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Occupation>)))]
pub async fn occupations(
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(q): Query<WindowQuery>,
) -> Result<Json<Vec<Occupation>>, AppError> {
    current.authorize(SpacePolicy::view_any, ()).await?;
    let spaces = within(space).await?;
    // una sola riga per occupazione: quella della palestra intera c'è su ognuna delle sue metà
    // SQL: `distinct on`, periodi `tstzrange` e nome dai jsonb i18n
    let rows = crate::sql::query(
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
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}
