//! Fusione guidata di due schede della stessa persona, campo per campo. È un'operazione: le sue
//! scritture condividono un `operation_id` e si annullano insieme (`undo_operation`).

use std::collections::HashMap;

use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::actions::persons::PersonInput;
use crate::actions::persons::validate;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{Media, Person, PersonMerge, PersonMergePolicy};
use crate::permissions::PERSON_MERGE;
use crate::sql::Fetch as _;
use crate::support::time::to_utc;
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

#[derive(Clone, Copy, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    Kept,
    Merged,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn store(
    current: CurrentAccount,
    Valid(req): Valid<MergeRequest>,
) -> laravel::Result<Json<MergeInfo>> {
    if req.kept_id == req.merged_id {
        return Err(AppError::MergeSame.into());
    }
    if req.fields.keys().any(|f| !FIELDS.contains(&f.as_str())) {
        return Err(AppError::MergeFieldUnknown.into());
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
         values ($1, $2, $3, $4, $5,
                 (((now() at time zone 'Europe/Rome') + make_interval(days => $6)) at time zone 'Europe/Rome') at time zone 'UTC')
         returning id, merged_at at time zone 'UTC', undo_until at time zone 'UTC'",
    )
    .bind(req.kept_id)
    .bind(req.merged_id)
    .bind(Value::Object(resolution))
    .bind(operation)
    .bind(current.id)
    .bind(UNDO_DAYS)
    .one()
    .await?;
    // la persona tenuta senza foto prende una copia di quella dell'altra; `media` non è nell'audit,
    // e `undo` la toglie dal `merge_id`
    if media::first(Collection::PersonPhoto, req.kept_id)
        .await?
        .is_none()
        && let Some(photo) = media::first(Collection::PersonPhoto, req.merged_id).await?
    {
        let copy = media::copy(&photo, req.kept_id).await?;
        // SQL: il segno della fusione nelle proprietà della copia
        crate::sql::query("update media set custom_properties = jsonb_build_object('merge_id', $2::text) where id = $1")
            .bind(copy.id)
            .bind(info.0)
            .exec()
            .await?;
    }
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
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<MergeInfo>>> {
    let person = person.id;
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
// la fusione si legge bloccata e solo se ancora annullabile: niente binding del modello
pub async fn undo(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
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
    // la copia della foto fatta dalla fusione, che l'audit non vede
    // SQL: le copie segnate con l'id della fusione
    let copies: Vec<Uuid> = crate::sql::query(
        "select id from media where model_type = $2 and collection = $3 and custom_properties->>'merge_id' = $1",
    )
    .bind(id.to_string())
    .bind(Collection::PersonPhoto.model_type())
    .bind(Collection::PersonPhoto.name())
    .scalar_all()
    .await?;
    for copy in copies {
        if let Some(m) = Media::find(copy).await? {
            media::delete(m).await?;
        }
    }
    events::emit(
        "person.merge_undone",
        "person",
        kept,
        json!({"merge_id": id}),
    )
    .await?;
    Ok(NoContent)
}
