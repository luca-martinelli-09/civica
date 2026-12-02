//! Doppioni e fusione guidata (analisi M2), decesso. Fusione e decesso sono operazioni: le loro
//! scritture condividono un `operation_id` e si annullano insieme (`undo_operation`).

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::permissions::{PERSON_MERGE, PERSON_SET_DECEASED};
use crate::persons::{PersonInput, PersonRow, validate};
use crate::tenancy::start_operation;

// shortcut: 30 giorni fissi; diventano un'impostazione dell'ente (platform.tenant.settings).
const UNDO_DAYS: i32 = 30;

/// Campi della scheda che la fusione sceglie uno per uno.
pub const FIELDS: &[&str] = &[
    "first_name",
    "last_name",
    "birth_date",
    "sex",
    "tax_code",
    "birth_place",
    "birth_country",
    "citizenship",
    "email",
    "phone",
    "street",
    "postal_code",
    "city",
    "province",
    "country",
    "preferred_locale",
];

#[derive(Serialize, utoipa::ToSchema)]
pub struct DuplicatePair {
    pub a: PersonRow,
    pub b: PersonRow,
    /// `email`, `phone`, `name_birth` (stesso nome e data di nascita), `name` (nome simile).
    pub reason: String,
}

#[derive(sqlx::FromRow)]
struct PairRow {
    a: Uuid,
    b: Uuid,
    reason: String,
}

/// Possibili doppioni: stessa email, stesso telefono, nome simile con la stessa data di nascita
/// (o senza date). Esclusi quelli segnalati come persone diverse. Permesso `person.merge`.
#[utoipa::path(get, path = "/persons/duplicates", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<DuplicatePair>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn duplicates(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<DuplicatePair>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_MERGE).await?;
    let pairs: Vec<PairRow> = sqlx::query_as(
        "with p as (select * from person where deleted_at is null and merged_into_person_id is null)
         select distinct on (a, b) a, b, reason from (
             select x.id as a, y.id as b,
                    case when lower(x.email) = lower(y.email) then 'email'
                         when x.phone = y.phone then 'phone'
                         when x.birth_date = y.birth_date then 'name_birth'
                         else 'name' end as reason,
                    case when lower(x.email) = lower(y.email) or x.phone = y.phone then 0
                         when x.birth_date = y.birth_date then 1 else 2 end as rank
             from p x join p y on x.id < y.id
             where lower(x.email) = lower(y.email)
                or x.phone = y.phone
                or (similarity(x.first_name || ' ' || x.last_name, y.first_name || ' ' || y.last_name) > 0.6
                    and (x.birth_date = y.birth_date or x.birth_date is null or y.birth_date is null))
         ) c
         where not exists (select 1 from person_not_duplicate n where n.person_id = c.a and n.other_person_id = c.b)
         order by a, b, rank
         limit 50",
    )
    .fetch_all(&mut *tx)
    .await?;
    let ids: Vec<Uuid> = pairs.iter().flat_map(|p| [p.a, p.b]).collect();
    let people: HashMap<Uuid, PersonRow> = sqlx::query_as::<_, PersonRow>(
        "select id, first_name, last_name, birth_date, tax_code, email, phone, city
         from person where id = any($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|p| (p.id, p))
    .collect();
    tx.commit().await?;
    Ok(Json(
        pairs
            .into_iter()
            .filter_map(|p| {
                Some(DuplicatePair {
                    a: people.get(&p.a)?.clone(),
                    b: people.get(&p.b)?.clone(),
                    reason: p.reason,
                })
            })
            .collect(),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PersonPair {
    pub person_id: Uuid,
    pub other_person_id: Uuid,
}

/// Segna due schede come persone diverse: non si propongono più come doppioni. Permesso `person.merge`.
#[utoipa::path(post, path = "/persons/not-duplicates", tag = "persons", request_body = PersonPair,
    security(("session" = [])),
    responses((status = 204, description = "Segnate"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn not_duplicate(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(pair): Json<PersonPair>,
) -> Result<StatusCode, AppError> {
    let (a, b) = if pair.person_id < pair.other_person_id {
        (pair.person_id, pair.other_person_id)
    } else {
        (pair.other_person_id, pair.person_id)
    };
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_MERGE).await?;
    sqlx::query(
        "insert into person_not_duplicate (person_id, other_person_id, by_account_id) values ($1, $2, $3)
         on conflict do nothing",
    )
    .bind(a)
    .bind(b)
    .bind(current.id)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() || db.is_check_violation() => {
            AppError::NotFound
        }
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Clone, Copy, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    Kept,
    Merged,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MergeRequest {
    /// Scheda che resta.
    pub kept_id: Uuid,
    /// Scheda unita nella prima: sparisce dagli elenchi, i suoi collegamenti passano all'altra.
    pub merged_id: Uuid,
    /// Per ogni campo, il valore di quale scheda tenere. Un campo non indicato tiene quello della
    /// scheda che resta, o quello dell'altra se è vuoto.
    #[serde(default)]
    pub fields: HashMap<String, Pick>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MergeInfo {
    pub id: Uuid,
    pub kept_person_id: Uuid,
    pub merged_person_id: Uuid,
    pub merged_name: String,
    pub merged_at: DateTime<Utc>,
    pub undo_until: DateTime<Utc>,
}

async fn person_json(conn: &mut PgConnection, id: Uuid) -> Result<Value, AppError> {
    sqlx::query_scalar(
        "select to_jsonb(p) from person p
         where id = $1 and deleted_at is null and merged_into_person_id is null",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)
}

/// Unisce due schede della stessa persona, campo per campo. Annullabile per 30 giorni.
/// Permesso `person.merge`.
#[utoipa::path(post, path = "/persons/merge", tag = "persons", request_body = MergeRequest,
    security(("session" = [])),
    responses((status = 200, body = MergeInfo),
              (status = 400, body = ErrorBody, description = "`merge.same_person`, `merge.both_accounts`, `merge.field_unknown`, errori della scheda"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn merge(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<MergeRequest>,
) -> Result<Json<MergeInfo>, AppError> {
    if req.kept_id == req.merged_id {
        return Err(AppError::MergeSame);
    }
    if req.fields.keys().any(|f| !FIELDS.contains(&f.as_str())) {
        return Err(AppError::MergeFieldUnknown);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_MERGE).await?;
    let operation = start_operation(&mut tx).await?;
    let kept = person_json(&mut tx, req.kept_id).await?;
    let merged = person_json(&mut tx, req.merged_id).await?;

    let mut chosen = serde_json::Map::new();
    let mut resolution = serde_json::Map::new();
    for field in FIELDS {
        let (k, m) = (kept[*field].clone(), merged[*field].clone());
        let value = match req.fields.get(*field) {
            Some(Pick::Merged) => m.clone(),
            Some(Pick::Kept) => k.clone(),
            None if k.is_null() => m.clone(),
            None => k.clone(),
        };
        resolution.insert(
            (*field).into(),
            json!({"kept": k, "merged": m, "chosen": value}),
        );
        chosen.insert((*field).into(), value);
    }
    let input: PersonInput = serde_json::from_value(Value::Object(chosen))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let input = validate(input, crate::tenancy::today(&mut tx).await?)?;

    // prima la scheda unita lascia il codice fiscale, poi la principale lo può prendere
    sqlx::query("update person set merged_into_person_id = $2, tax_code = null where id = $1")
        .bind(req.merged_id)
        .bind(req.kept_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("select merge_person_refs($1, $2)")
        .bind(req.kept_id)
        .bind(req.merged_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.message() == "merge.both_accounts" => {
                AppError::MergeBothAccounts
            }
            sqlx::Error::Database(db) if db.is_unique_violation() || db.is_check_violation() => {
                AppError::MergeConflict
            }
            _ => e.into(),
        })?;
    crate::persons::overwrite(&mut tx, req.kept_id, input).await?;

    let info: (Uuid, DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "insert into person_merge (kept_person_id, merged_person_id, resolution, operation_id,
                                   merged_by_account_id, undo_until)
         values ($1, $2, $3, $4, $5, now() + make_interval(days => $6))
         returning id, merged_at, undo_until",
    )
    .bind(req.kept_id)
    .bind(req.merged_id)
    .bind(Value::Object(resolution))
    .bind(operation)
    .bind(current.id)
    .bind(UNDO_DAYS)
    .fetch_one(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        "person.merged",
        "person",
        req.kept_id,
        json!({"merged_person_id": req.merged_id, "operation_id": operation}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(MergeInfo {
        id: info.0,
        kept_person_id: req.kept_id,
        merged_person_id: req.merged_id,
        merged_name: format!(
            "{} {}",
            merged["first_name"].as_str().unwrap_or_default(),
            merged["last_name"].as_str().unwrap_or_default()
        ),
        merged_at: info.1,
        undo_until: info.2,
    }))
}

/// Fusioni ancora annullabili in cui la persona è la scheda che resta. Permesso `person.merge`.
#[utoipa::path(get, path = "/persons/{id}/merges", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<MergeInfo>)))]
pub async fn merges(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<MergeInfo>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    if !crate::permissions::has(&mut tx, current.id, PERSON_MERGE).await? {
        return Ok(Json(vec![]));
    }
    let rows = sqlx::query_as(
        "select m.id, m.kept_person_id, m.merged_person_id, p.first_name || ' ' || p.last_name as merged_name,
                m.merged_at, m.undo_until
         from person_merge m join person p on p.tenant_id = m.tenant_id and p.id = m.merged_person_id
         where m.kept_person_id = $1 and m.undone_at is null and m.undo_until > now()
         order by m.merged_at desc",
    )
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Annulla una fusione: le due schede tornano come prima. Permesso `person.merge`.
#[utoipa::path(post, path = "/merges/{id}/undo", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Annullata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente, già annullata o scaduta")))]
pub async fn undo_merge(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_MERGE).await?;
    let (operation, kept): (Uuid, Uuid) = sqlx::query_as(
        "update person_merge set undone_at = now(), undone_by_account_id = $2
         where id = $1 and undone_at is null and undo_until > now()
         returning operation_id, kept_person_id",
    )
    .bind(id)
    .bind(current.id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    start_operation(&mut tx).await?;
    sqlx::query("select undo_operation($1)")
        .bind(operation)
        .execute(&mut *tx)
        .await?;
    events::emit(
        &mut tx,
        "person.merge_undone",
        "person",
        kept,
        json!({"merge_id": id}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Decesso ─────────────────────────

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Deceased {
    pub deceased_on: NaiveDate,
}

/// Registra il decesso: account disattivato, ruoli e tutele in cui è tutore chiusi, nessuna
/// comunicazione; per ogni minore rimasto senza quel tutore una nota fissata alla segreteria.
/// Annullabile. Permesso `person.set_deceased`.
#[utoipa::path(post, path = "/persons/{id}/deceased", tag = "persons", params(("id" = Uuid, Path)),
    request_body = Deceased, security(("session" = [])),
    responses((status = 204, description = "Registrato"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`: data futura"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_deceased(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(req): Json<Deceased>,
) -> Result<StatusCode, AppError> {
    if req.deceased_on > crate::tenancy::today_offline() {
        return Err(AppError::DatesInvalid);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_SET_DECEASED).await?;
    let operation = start_operation(&mut tx).await?;
    let name: String = sqlx::query_scalar(
        "update person set deceased_on = $2 where id = $1 and deceased_on is null and deleted_at is null
         returning first_name || ' ' || last_name",
    )
    .bind(person)
    .bind(req.deceased_on)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let wards: Vec<Uuid> = sqlx::query_scalar(
        "update guardianship set valid_to = greatest(current_date, valid_from), end_reason = 'death'
         where guardian_id = $1 and valid_to is null returning ward_id",
    )
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    let note = crate::i18n::t(
        &current.tenant.default_locale,
        "notice-guardian-deceased",
        &[
            ("name", &name),
            ("date", &req.deceased_on.format("%d/%m/%Y").to_string()),
        ],
    );
    sqlx::query(
        "insert into person_note (person_id, body, pinned)
         select p.id, $2, true from person p
         where p.id = any($1) and (p.birth_date is null or p.birth_date > current_date - interval '18 years')",
    )
    .bind(&wards)
    .bind(note)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "update account set status = 'disabled' where person_id = $1 and status <> 'disabled'",
    )
    .bind(person)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "update role_assignment ra set valid_to = greatest(current_date - 1, ra.valid_from)
         from account a where a.tenant_id = ra.tenant_id and a.id = ra.account_id and a.person_id = $1
           and (ra.valid_to is null or ra.valid_to >= current_date)",
    )
    .bind(person)
    .execute(&mut *tx)
    .await?;
    sqlx::query("delete from session s using account a where a.tenant_id = s.tenant_id and a.id = s.account_id and a.person_id = $1")
        .bind(person)
        .execute(&mut *tx)
        .await?;
    events::emit(
        &mut tx,
        "person.deceased",
        "person",
        person,
        json!({"operation_id": operation}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Annulla la registrazione del decesso (errore di segreteria): tutto torna come prima.
/// Permesso `person.set_deceased`.
#[utoipa::path(delete, path = "/persons/{id}/deceased", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Annullato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn undo_deceased(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_SET_DECEASED).await?;
    let operation: Option<String> = sqlx::query_scalar(
        "select e.payload ->> 'operation_id' from domain_event e join person p on p.id = e.subject_id
         where e.subject_table = 'person' and e.subject_id = $1 and e.type = 'person.deceased'
           and p.deceased_on is not null
         order by e.occurred_at desc limit 1",
    )
    .bind(person)
    .fetch_optional(&mut *tx)
    .await?;
    let operation = operation
        .and_then(|o| Uuid::parse_str(&o).ok())
        .ok_or(AppError::NotFound)?;
    start_operation(&mut tx).await?;
    sqlx::query("select undo_operation($1)")
        .bind(operation)
        .execute(&mut *tx)
        .await?;
    events::emit(
        &mut tx,
        "person.deceased_undone",
        "person",
        person,
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
