//! Doppioni e fusione guidata (analisi M2), decesso. Fusione e decesso sono operazioni: le loro
//! scritture condividono un `operation_id` e si annullano insieme (`undo_operation`).

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use uuid::Uuid;

use crate::actions::persons::validate;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::persons::{PersonInput, PersonRow};
use crate::models::{
    Account, EndReason, Guardianship, Person, PersonMerge, PersonMergePolicy, PersonNote,
};
use crate::permissions::{PERSON_MERGE, PERSON_SET_DECEASED};
use crate::support::time::{from_naive, to_utc};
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
pub async fn duplicates(current: CurrentAccount) -> Result<Json<Vec<DuplicatePair>>, AppError> {
    current.authorize(PersonMergePolicy::create, ()).await?;
    // SQL: CTE con autojoin e `similarity` (pg_trgm) sui nomi
    let pairs: Vec<PairRow> = crate::sql::query(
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
    ).all()
    .await?;
    let ids: Vec<Uuid> = pairs.iter().flat_map(|p| [p.a, p.b]).collect();
    let people: HashMap<Uuid, PersonRow> = Person::query()
        .filter(Person::id.is_in(&ids))
        .get()
        .await?
        .into_iter()
        .map(|p| (p.id, PersonRow::from(p)))
        .collect();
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
    current: CurrentAccount,
    Json(pair): Json<PersonPair>,
) -> Result<StatusCode, AppError> {
    let (a, b) = if pair.person_id < pair.other_person_id {
        (pair.person_id, pair.other_person_id)
    } else {
        (pair.other_person_id, pair.person_id)
    };
    current.authorize(PersonMergePolicy::create, ()).await?;
    db::table("person_not_duplicate")
        .insert_or_ignore(values! {
            person_id: a,
            other_person_id: b,
            by_account_id: current.id,
        })
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() || db.is_check_violation() => {
                AppError::NotFound
            }
            _ => e.into(),
        })?;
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

#[derive(Serialize, utoipa::ToSchema)]
pub struct MergeInfo {
    pub id: Uuid,
    pub kept_person_id: Uuid,
    pub merged_person_id: Uuid,
    pub merged_name: String,
    pub merged_at: DateTime<Utc>,
    pub undo_until: DateTime<Utc>,
}

/// La scheda come JSON, con le colonne per nome: la fusione sceglie i campi uno per uno.
async fn person_json(id: Uuid) -> Result<Value, AppError> {
    let person = Person::query()
        .filter(Person::id.eq(id))
        .filter(Person::deleted_at.is_null() & Person::merged_into_person_id.is_null())
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    serde_json::to_value(person).map_err(|e| AppError::Internal(e.to_string()))
}

/// Unisce due schede della stessa persona, campo per campo. Annullabile per 30 giorni.
/// Permesso `person.merge`.
#[utoipa::path(post, path = "/persons/merge", tag = "persons", request_body = MergeRequest,
    security(("session" = [])),
    responses((status = 200, body = MergeInfo),
              (status = 400, body = ErrorBody, description = "`merge.same_person`, `merge.both_accounts`, `merge.field_unknown`, errori della scheda"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn merge(
    current: CurrentAccount,
    Json(req): Json<MergeRequest>,
) -> Result<Json<MergeInfo>, AppError> {
    if req.kept_id == req.merged_id {
        return Err(AppError::MergeSame);
    }
    if req.fields.keys().any(|f| !FIELDS.contains(&f.as_str())) {
        return Err(AppError::MergeFieldUnknown);
    }
    current.authorize(PersonMergePolicy::create, ()).await?;
    let operation = start_operation().await?;
    let kept = person_json(req.kept_id).await?;
    let merged = person_json(req.merged_id).await?;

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
    let input = validate(input, crate::tenancy::today().await?)?;

    // prima la scheda unita lascia il codice fiscale, poi la principale lo può prendere
    update!(Person::query().filter(Person::id.eq(req.merged_id)) {
        merged_into_person_id: req.kept_id,
        tax_code: None::<String>,
    })
    .await?;
    // SQL: funzione del database che sposta i collegamenti della scheda unita
    crate::sql::query("select merge_person_refs($1, $2)")
        .bind(req.kept_id)
        .bind(req.merged_id)
        .exec()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.message() == "merge.both_accounts" => AppError::MergeBothAccounts,
            Some(db) if db.is_unique_violation() || db.is_check_violation() => {
                AppError::MergeConflict
            }
            _ => e.into(),
        })?;
    crate::actions::persons::overwrite(req.kept_id, input).await?;

    // SQL: `undo_until` a 30 giorni di calendario nel fuso dell'ente (`make_interval`), dallo stesso `now()`
    let info: (Uuid, DateTime<Utc>, DateTime<Utc>) = crate::sql::query(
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
    .one()
    .await?;
    events::emit(
        "person.merged",
        "person",
        req.kept_id,
        json!({"merged_person_id": req.merged_id, "operation_id": operation}),
    )
    .await?;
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
#[utoipa::path(get, path = "/persons/{person}/merges", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<MergeInfo>)))]
pub async fn merges(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<MergeInfo>>, AppError> {
    if !crate::permissions::has(current.id, PERSON_MERGE).await? {
        return Ok(Json(vec![]));
    }
    let rows = PersonMerge::query()
        .filter(PersonMerge::kept_person_id.eq(person) & PersonMerge::is_undoable())
        .with(PersonMerge::merged_person)
        .order_by(PersonMerge::merged_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|m| MergeInfo {
            id: m.id,
            kept_person_id: m.kept_person_id,
            merged_person_id: m.merged_person_id,
            merged_name: format!(
                "{} {}",
                m.merged_person.first_name, m.merged_person.last_name
            ),
            merged_at: to_utc(m.merged_at),
            undo_until: to_utc(m.undo_until),
        })
        .collect();
    Ok(Json(rows))
}

/// Annulla una fusione: le due schede tornano come prima. Permesso `person.merge`.
#[utoipa::path(post, path = "/merges/{merge}/undo", tag = "persons", params(("merge" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Annullata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente, già annullata o scaduta")))]
pub async fn undo_merge(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    current.authorize(PersonMergePolicy::update, ()).await?;
    let mut merge = PersonMerge::query()
        .filter(PersonMerge::id.eq(id) & PersonMerge::is_undoable())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    update!(merge {
        undone_at: laravel::now().timestamp(),
        undone_by_account_id: current.id,
    })
    .await?;
    let (operation, kept) = (merge.operation_id, merge.kept_person_id);
    start_operation().await?;
    // SQL: funzione del database che annulla le scritture dell'operazione
    crate::sql::query("select undo_operation($1)")
        .bind(operation)
        .exec()
        .await?;
    events::emit(
        "person.merge_undone",
        "person",
        kept,
        json!({"merge_id": id}),
    )
    .await?;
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
#[utoipa::path(post, path = "/persons/{person}/deceased", tag = "persons", params(("person" = Uuid, Path)),
    request_body = Deceased, security(("session" = [])),
    responses((status = 204, description = "Registrato"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`: data futura"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_deceased(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(req): Json<Deceased>,
) -> Result<StatusCode, AppError> {
    if req.deceased_on > crate::tenancy::today_offline() {
        return Err(AppError::DatesInvalid);
    }
    current.require(PERSON_SET_DECEASED).await?;
    let operation = start_operation().await?;
    let mut deceased = Person::query()
        .filter(Person::id.eq(person))
        .filter(Person::deceased_on.is_null() & Person::deleted_at.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    update!(deceased {
        deceased_on: from_naive(req.deceased_on),
    })
    .await?;
    let name = format!("{} {}", deceased.first_name, deceased.last_name);
    let today = from_naive(crate::tenancy::today().await?);
    let mut wards = Vec::new();
    for mut guardianship in Guardianship::query()
        .filter(Guardianship::guardian_id.eq(person) & Guardianship::is_open())
        .get()
        .await?
    {
        let valid_to = today.max(guardianship.valid_from);
        update!(guardianship {
            valid_to,
            end_reason: EndReason::Death,
        })
        .await?;
        wards.push(guardianship.ward_id);
    }
    let note = crate::i18n::t(
        &current.tenant.default_locale,
        "notice-guardian-deceased",
        &[
            ("name", &name),
            ("date", &req.deceased_on.format("%d/%m/%Y").to_string()),
        ],
    );
    let minors = Person::query()
        .filter(Person::id.is_in(&wards))
        .filter(db::raw!(
            "birth_date is null or birth_date > current_date - interval '18 years'"
        ))
        .pluck(Person::id)
        .await?;
    for minor in minors {
        create!(PersonNote {
            person_id: minor,
            body: &note,
            pinned: true,
        })
        .await?;
    }
    update!(Account::query()
        .filter(Account::person_id.eq(person) & Account::status.ne("disabled")) {
        status: "disabled",
    })
    .await?;
    let accounts = db::table("account")
        .select(["id"])
        .filter(col("person_id").eq(person));
    db::table("role_assignment")
        .filter(col("account_id").is_in(accounts.clone()))
        .filter(db::raw!("valid_to is null or valid_to >= current_date"))
        .update(values! { valid_to: db::raw!("greatest(current_date - 1, valid_from)") })
        .await?;
    db::table("sessions")
        .filter(col("user_id").is_in(accounts))
        .delete()
        .await?;
    events::emit(
        "person.deceased",
        "person",
        person,
        json!({"operation_id": operation}),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Annulla la registrazione del decesso (errore di segreteria): tutto torna come prima.
/// Permesso `person.set_deceased`.
#[utoipa::path(delete, path = "/persons/{person}/deceased", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Annullato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn undo_deceased(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    current.require(PERSON_SET_DECEASED).await?;
    // SQL: l'operazione dal payload jsonb (`->>`) dell'ultimo evento di decesso
    let operation: Option<String> = crate::sql::query(
        "select e.payload ->> 'operation_id' from domain_event e join person p on p.id = e.subject_id
         where e.subject_table = 'person' and e.subject_id = $1 and e.type = 'person.deceased'
           and p.deceased_on is not null
         order by e.occurred_at desc limit 1",
    )
    .bind(person).scalar_optional()
    .await?;
    let operation = operation
        .and_then(|o| Uuid::parse_str(&o).ok())
        .ok_or(AppError::NotFound)?;
    start_operation().await?;
    // SQL: funzione del database che annulla le scritture dell'operazione
    crate::sql::query("select undo_operation($1)")
        .bind(operation)
        .exec()
        .await?;
    events::emit("person.deceased_undone", "person", person, json!({})).await?;
    Ok(StatusCode::NO_CONTENT)
}
