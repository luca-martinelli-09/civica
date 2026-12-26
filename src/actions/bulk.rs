//! Modifiche in massa: la stessa modifica su molti record, da un elenco chiuso di azioni. Sempre in
//! due passi: l'anteprima fissa gli id e i valori di prima, l'esecuzione tocca solo quegli id e
//! salta chi è cambiato nel frattempo. Si annulla rimettendo i valori di prima, ma solo dove il
//! record è ancora come la modifica l'ha lasciato. Lo usano l'API (e quindi l'MCP) e le pagine.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::actions::persons::{clean_tag, clean_tags};
use crate::actions::{custom_fields, data_reviews};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::permissions::{MEMBERSHIP_ADMIT, MEMBERSHIP_STATUS_SET, PERSON_WRITE};
use crate::sql::{Fetch as _, Jsonb};

/// Record al massimo in una modifica.
pub const MAX_ITEMS: usize = 500;
/// Minuti di validità di un'anteprima.
const PREVIEW_MINUTES: i32 = 15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    MembershipCategory,
    MembershipCustom,
    MembershipStatus,
    PersonCustom,
    PersonArchive,
    PersonAddTag,
    PersonRemoveTag,
    PersonRequestReview,
    OrganizationCustom,
}

impl Action {
    fn parse(entity: &str, action: &str) -> Result<Self, AppError> {
        match (entity, action) {
            ("memberships", "set_category") => Ok(Self::MembershipCategory),
            ("memberships", "set_custom") => Ok(Self::MembershipCustom),
            ("memberships", "set_status") => Ok(Self::MembershipStatus),
            ("persons", "set_custom") => Ok(Self::PersonCustom),
            ("persons", "set_archived") => Ok(Self::PersonArchive),
            ("persons", "add_tag") => Ok(Self::PersonAddTag),
            ("persons", "remove_tag") => Ok(Self::PersonRemoveTag),
            ("persons", "request_review") => Ok(Self::PersonRequestReview),
            ("organizations", "set_custom") => Ok(Self::OrganizationCustom),
            _ => Err(AppError::BulkChangeInvalid("bulk.action_unknown")),
        }
    }

    fn permission(self) -> &'static str {
        match self {
            Self::MembershipCategory | Self::MembershipCustom => MEMBERSHIP_ADMIT,
            Self::MembershipStatus => MEMBERSHIP_STATUS_SET,
            Self::PersonCustom
            | Self::PersonArchive
            | Self::PersonAddTag
            | Self::PersonRemoveTag
            | Self::PersonRequestReview
            | Self::OrganizationCustom => PERSON_WRITE,
        }
    }
}

/// Su quali record: gli id, un filtro con la sintassi di `query_data`, o tutti (`all`).
#[derive(Default, Debug)]
pub struct Target {
    pub ids: Vec<Uuid>,
    pub filter: Option<String>,
    pub all: bool,
}

#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema, Debug)]
pub struct Item {
    pub id: Uuid,
    pub label: String,
    #[schema(value_type = Object)]
    pub before: Value,
    #[schema(value_type = Object)]
    pub after: Value,
    /// `pending`, `applied`, `skipped`, `undone`.
    pub outcome: String,
    /// Perché è saltato: `bulk.unchanged`, `bulk.changed`, `not_found`, `membership.ended`,
    /// `bulk.status_unavailable` (lo stato non è fra quelli manuali del socio, o chiude il rapporto),
    /// `data_review.unreachable` (nessuno può vedere la persona nel portale). Su un record applicato,
    /// `data_review.not_notified`: l'avviso chiesto non è partito per nessuno.
    pub reason: Option<String>,
}

/// Una modifica in massa: in anteprima, eseguita o annullata.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BulkChange {
    pub id: Uuid,
    pub entity: String,
    pub action: String,
    #[schema(value_type = Object)]
    pub values: Value,
    /// `preview`, `applied`, `undone`.
    pub status: String,
    /// Record che cambiano (in anteprima) o cambiati.
    pub changed: usize,
    pub skipped: usize,
    pub items: Vec<Item>,
    pub created_at: DateTime<Utc>,
    /// Fino a quando l'anteprima si può eseguire.
    pub expires_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    entity: String,
    action: String,
    payload: Value,
    items: Jsonb<Vec<Item>>,
    status: String,
    created_at: chrono::NaiveDateTime,
    expires_at: chrono::NaiveDateTime,
}

impl From<Row> for BulkChange {
    fn from(r: Row) -> Self {
        let items = r.items.0;
        let done = if r.status == "preview" {
            "pending"
        } else {
            "applied"
        };
        Self {
            id: r.id,
            changed: items
                .iter()
                .filter(|i| i.outcome == done || i.outcome == "undone")
                .count(),
            skipped: items.iter().filter(|i| i.outcome == "skipped").count(),
            items,
            entity: r.entity,
            action: r.action,
            values: r.payload,
            status: r.status,
            created_at: r.created_at.and_utc(),
            expires_at: r.expires_at.and_utc(),
        }
    }
}

/// Il valore da scrivere, controllato una volta per tutti.
async fn checked_values(
    current: &CurrentAccount,
    action: Action,
    values: &Map<String, Value>,
) -> Result<Value, AppError> {
    match action {
        Action::MembershipCategory => {
            let category = values
                .get("category")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .ok_or(AppError::MembershipInvalid)?;
            Ok(json!(category))
        }
        Action::MembershipCustom | Action::PersonCustom | Action::OrganizationCustom => {
            if values.is_empty() {
                return Err(AppError::CustomValueInvalid);
            }
            let entity = match action {
                Action::PersonCustom => "person",
                Action::OrganizationCustom => "organization",
                _ => "membership",
            };
            Ok(Value::Object(
                custom_fields::checked(current, entity, values).await?,
            ))
        }
        Action::MembershipStatus => {
            let text = |k: &str| {
                values
                    .get(k)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
            };
            let (Some(code), Some(_reason)) = (text("code"), text("reason")) else {
                return Err(AppError::MembershipInvalid);
            };
            Ok(json!({ "code": code, "manual": true }))
        }
        Action::PersonArchive => values
            .get("archived")
            .and_then(Value::as_bool)
            .map(Value::Bool)
            .ok_or(AppError::BulkChangeInvalid("bulk.values_invalid")),
        Action::PersonAddTag | Action::PersonRemoveTag => {
            let tag = values
                .get("tag")
                .and_then(Value::as_str)
                .ok_or(AppError::PersonTagInvalid)?;
            Ok(json!(clean_tag(tag)?))
        }
        Action::PersonRequestReview => {
            let reason = values
                .get("reason")
                .and_then(Value::as_str)
                .ok_or(AppError::DataReviewReasonInvalid)?;
            if values.get("notify").is_some_and(|n| !n.is_boolean()) {
                return Err(AppError::BulkChangeInvalid("bulk.values_invalid"));
            }
            Ok(json!(data_reviews::clean_reason(reason)?))
        }
    }
}

/// Il valore di un record dopo la modifica: per i tag dipende da quelli che ha già.
fn next(action: Action, current: &Value, checked: &Value) -> Result<Value, AppError> {
    let tags = || {
        current
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
    };
    let tag = checked.as_str().unwrap_or_default();
    Ok(match action {
        Action::PersonAddTag => json!(clean_tags(tags().chain([tag]))?),
        Action::PersonRemoveTag => json!(
            tags()
                .filter(|t| t.to_lowercase() != tag.to_lowercase())
                .collect::<Vec<_>>()
        ),
        _ => checked.clone(),
    })
}

/// Gli id dal filtro o tutti, con le regole di visibilità e i permessi dell'account.
async fn target_ids(
    current: &CurrentAccount,
    entity: &str,
    target: &Target,
) -> Result<Vec<Uuid>, AppError> {
    let filter = target
        .filter
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty());
    let ids = match (target.ids.is_empty(), filter, target.all) {
        (false, None, false) => target.ids.clone(),
        (true, Some(f), false) => {
            // il filtro arriva anche a rate e pagamenti: una chiave o un assistente deve poterli
            // interrogare (`/queries`), non solo leggere l'anagrafica
            if crate::mcp::current().is_some_and(|c| {
                !crate::actions::oauth::allows(&c.levels, &axum::http::Method::GET, "/queries")
            }) {
                return Err(AppError::Forbidden(crate::permissions::DATA_EXPORT));
            }
            query_ids(current, &format!("{entity}?$select=id&$filter={f}")).await?
        }
        (true, None, true) => query_ids(current, &format!("{entity}?$select=id")).await?,
        _ => return Err(AppError::BulkChangeInvalid("bulk.target_invalid")),
    };
    let mut seen = std::collections::HashSet::new();
    let ids: Vec<Uuid> = ids.into_iter().filter(|id| seen.insert(*id)).collect();
    if ids.is_empty() {
        return Err(AppError::BulkChangeInvalid("bulk.target_empty"));
    }
    if ids.len() > MAX_ITEMS {
        return Err(AppError::BulkChangeInvalid("bulk.too_many"));
    }
    Ok(ids)
}

async fn query_ids(current: &CurrentAccount, text: &str) -> Result<Vec<Uuid>, AppError> {
    let out = crate::actions::odata::run(text, current.id, MAX_ITEMS as u32 + 1, 0).await?;
    if out.total > MAX_ITEMS {
        return Err(AppError::BulkChangeInvalid("bulk.too_many"));
    }
    Ok(out
        .table
        .rows
        .iter()
        .filter_map(|r| match r.first() {
            Some(crate::tabular::Cell::Text(t)) => t.parse().ok(),
            _ => None,
        })
        .collect())
}

/// Lo stato attuale di ogni record: etichetta, il valore che l'azione tocca, se è modificabile.
async fn snapshot(
    action: Action,
    ids: &[Uuid],
    after: &Value,
) -> Result<Vec<(Uuid, String, Value, bool)>, AppError> {
    // per lo stato: il codice da dare, che deve essere uno stato manuale che non chiude il rapporto
    let code = after
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let sql = match action {
        Action::MembershipStatus => {
            "select m.id,
                    concat_ws(' ', coalesce(nullif(concat_ws(' ', p.last_name, p.first_name), ''), o.name),
                              '#' || m.member_number) as label,
                    jsonb_build_object('code', m.status_code, 'manual', m.status_is_manual) as value,
                    m.ended_on is null and $2::boolean is not null and exists (
                      select 1 from membership_status_rule r
                      where r.legal_entity_id = m.legal_entity_id and r.code = $3 and r.is_manual
                        and not r.ends_membership
                        and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)) as open
             from membership m
             left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
             left join organization o on o.tenant_id = m.tenant_id and o.id = m.organization_id
             where m.id = any($1)"
        }
        Action::PersonArchive | Action::PersonAddTag | Action::PersonRemoveTag => {
            "select id, concat_ws(' ', last_name, first_name) as label,
                    case when $2 then to_jsonb(archived_at is not null) else tags end as value,
                    deleted_at is null and merged_into_person_id is null and $3::text is not null as open
             from person where id = any($1)"
        }
        Action::MembershipCategory | Action::MembershipCustom => {
            "select m.id,
                    concat_ws(' ', coalesce(nullif(concat_ws(' ', p.last_name, p.first_name), ''), o.name),
                              '#' || m.member_number) as label,
                    case when $2 then to_jsonb(m.category) else m.custom end as value,
                    m.ended_on is null or not $2 as open
             from membership m
             left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
             left join organization o on o.tenant_id = m.tenant_id and o.id = m.organization_id
             where m.id = any($1) and $3::text is not null"
        }
        // il motivo della richiesta di revisione aperta, o null
        Action::PersonRequestReview => {
            "select p.id, concat_ws(' ', p.last_name, p.first_name) as label,
                    coalesce((select to_jsonb(r.reason) from data_review_request r
                              where r.person_id = p.id and r.completed_at is null), 'null'::jsonb) as value,
                    p.deleted_at is null and p.merged_into_person_id is null and $2::boolean is not null
                    and $3::text is not null as open
             from person p where p.id = any($1)"
        }
        Action::PersonCustom => {
            "select id, concat_ws(' ', last_name, first_name) as label, custom as value,
                    deleted_at is null and merged_into_person_id is null and $2::boolean is not null
                    and $3::text is not null as open
             from person where id = any($1)"
        }
        Action::OrganizationCustom => {
            "select id, name as label, custom as value,
                    deleted_at is null and merged_into_organization_id is null and $2::boolean is not null
                    and $3::text is not null as open
             from organization where id = any($1)"
        }
    };
    Ok(crate::sql::query(sql)
        .bind(ids)
        .bind(matches!(
            action,
            Action::MembershipCategory | Action::PersonArchive
        ))
        .bind(code)
        .all()
        .await?)
}

/// La parte del valore attuale che l'azione cambia: per i campi solo le chiavi toccate.
fn touched(action: Action, current: &Value, after: &Value) -> Value {
    match (action, after) {
        (
            Action::MembershipCustom | Action::PersonCustom | Action::OrganizationCustom,
            Value::Object(keys),
        ) => Value::Object(
            keys.keys()
                .map(|k| (k.clone(), current.get(k).cloned().unwrap_or(Value::Null)))
                .collect(),
        ),
        _ => current.clone(),
    }
}

async fn write(action: Action, id: Uuid, value: &Value, payload: &Value) -> Result<(), AppError> {
    match action {
        Action::MembershipStatus => {
            let member = crate::models::Membership::find_or_fail(id).await?;
            let text = |k: &str| payload.get(k).and_then(Value::as_str).map(str::trim);
            let reason = text("reason").unwrap_or("modifica in massa");
            match value.get("code").and_then(Value::as_str) {
                Some(code) if value["manual"] == true => {
                    crate::actions::memberships::set_manual(
                        member,
                        code,
                        reason,
                        text("ref"),
                        None,
                    )
                    .await?;
                }
                // lo stato era calcolato: torna al calcolo
                _ => {
                    crate::sql::query(
                        "update membership set status_is_manual = false where id = $1",
                    )
                    .bind(id)
                    .exec()
                    .await?;
                    let today = crate::tenancy::today().await?;
                    crate::membership::recompute(Some(id), today, reason).await?;
                }
            }
        }
        Action::PersonArchive => {
            crate::sql::query(
                "update person set archived_at = case when $2
                   then coalesce(archived_at, (now() at time zone 'utc')) end
                 where id = $1",
            )
            .bind(id)
            .bind(value.as_bool().unwrap_or_default())
            .exec()
            .await?;
        }
        Action::PersonAddTag | Action::PersonRemoveTag => {
            crate::sql::query("update person set tags = $2 where id = $1")
                .bind(id)
                .bind(Jsonb(value))
                .exec()
                .await?;
        }
        Action::MembershipCategory => {
            crate::sql::query("update membership set category = $2 where id = $1")
                .bind(id)
                .bind(value.as_str().unwrap_or_default())
                .exec()
                .await?;
            let today = crate::tenancy::today().await?;
            crate::membership::recompute(Some(id), today, "cambio di categoria in massa").await?;
        }
        // le chiavi con null si tolgono, le altre si sostituiscono
        Action::MembershipCustom => {
            crate::sql::query(
                "update membership set custom = jsonb_strip_nulls(custom || $2) where id = $1",
            )
            .bind(id)
            .bind(Jsonb(value))
            .exec()
            .await?;
        }
        Action::PersonCustom => {
            crate::sql::query(
                "update person set custom = jsonb_strip_nulls(custom || $2) where id = $1",
            )
            .bind(id)
            .bind(Jsonb(value))
            .exec()
            .await?;
        }
        Action::OrganizationCustom => {
            crate::sql::query(
                "update organization set custom = jsonb_strip_nulls(custom || $2) where id = $1",
            )
            .bind(id)
            .bind(Jsonb(value))
            .exec()
            .await?;
        }
        // con un motivo apre (o corregge) la richiesta; con null, l'annullo, la toglie
        Action::PersonRequestReview => match value.as_str() {
            Some(reason) => {
                data_reviews::open(id, reason).await?;
            }
            None => data_reviews::drop_open(id).await?,
        },
    }
    Ok(())
}

fn skipped(mut item: Item, reason: &str) -> Item {
    item.outcome = "skipped".into();
    item.reason = Some(reason.into());
    item
}

/// L'anteprima: chi cambia (prima e dopo) e chi si salta, con gli id fissati.
pub async fn preview(
    current: &CurrentAccount,
    entity: &str,
    action_name: &str,
    target: &Target,
    values: &Map<String, Value>,
) -> Result<BulkChange, AppError> {
    let action = Action::parse(entity, action_name)?;
    current.require(action.permission()).await?;
    let after = checked_values(current, action, values).await?;
    let ids = target_ids(current, entity, target).await?;
    let found = snapshot(action, &ids, &after).await?;
    let unreachable = if action == Action::PersonRequestReview {
        data_reviews::unreachable(&ids).await?
    } else {
        vec![]
    };
    let checked = after;
    let items: Vec<Item> = ids
        .iter()
        .map(|id| {
            let after = found
                .iter()
                .find(|f| f.0 == *id)
                .map(|f| next(action, &f.2, &checked))
                .transpose()?
                .unwrap_or_else(|| checked.clone());
            let Some((_, label, value, open)) = found.iter().find(|f| f.0 == *id) else {
                return Ok(skipped(
                    Item {
                        id: *id,
                        label: String::new(),
                        before: Value::Null,
                        after: after.clone(),
                        outcome: String::new(),
                        reason: None,
                    },
                    "not_found",
                ));
            };
            let before = touched(action, value, &checked);
            let item = Item {
                id: *id,
                label: label.clone(),
                before: before.clone(),
                after: after.clone(),
                outcome: "pending".into(),
                reason: None,
            };
            Ok(match () {
                _ if !open && action == Action::MembershipCategory => {
                    skipped(item, "membership.ended")
                }
                _ if !open && action == Action::MembershipStatus => {
                    skipped(item, "bulk.status_unavailable")
                }
                _ if !open => skipped(item, "not_found"),
                _ if unreachable.contains(id) => skipped(item, "data_review.unreachable"),
                _ if before == after => skipped(item, "bulk.unchanged"),
                _ => item,
            })
        })
        .collect::<Result<_, AppError>>()?;
    let row: Row = crate::sql::query(
        "insert into bulk_change (account_id, entity, action, payload, items, expires_at)
         values ($1, $2, $3, $4, $5, (now() at time zone 'utc') + make_interval(mins => $6))
         returning id, entity, action, payload, items, status, created_at, expires_at",
    )
    .bind(current.id)
    .bind(entity)
    .bind(action_name)
    .bind(Jsonb(Value::Object(values.clone())))
    .bind(Jsonb(&items))
    .bind(PREVIEW_MINUTES)
    .one()
    .await?;
    Ok(row.into())
}

const SELECT: &str = "select id, entity, action, payload, items, status, created_at, expires_at
                      from bulk_change where id = $1";

pub async fn find(id: Uuid) -> Result<BulkChange, AppError> {
    let row: Option<Row> = crate::sql::query(SELECT).bind(id).optional().await?;
    Ok(row.ok_or(AppError::NotFound)?.into())
}

/// Toglie da una modifica dei campi aggiuntivi i valori che chi guarda non può vedere.
pub async fn hide(current: &CurrentAccount, change: BulkChange) -> Result<BulkChange, AppError> {
    if change.action != "set_custom" {
        return Ok(change);
    }
    let seen =
        crate::actions::custom_fields::visible_values(current, change.entity.trim_end_matches('s'))
            .await?;
    let keep = |v: Value| match v {
        Value::Object(m) => {
            Value::Object(m.into_iter().filter(|(k, _)| seen.contains(k)).collect())
        }
        other => other,
    };
    Ok(BulkChange {
        values: keep(change.values),
        items: change
            .items
            .into_iter()
            .map(|i| Item {
                before: keep(i.before),
                after: keep(i.after),
                ..i
            })
            .collect(),
        ..change
    })
}

/// Le ultime modifiche in massa dell'ente.
pub async fn recent() -> Result<Vec<BulkChange>, AppError> {
    let rows: Vec<Row> = crate::sql::query(
        "select id, entity, action, payload, items, status, created_at, expires_at
         from bulk_change where status <> 'preview' order by created_at desc limit 50",
    )
    .all()
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

async fn locked(current: &CurrentAccount, id: Uuid) -> Result<(Action, Row), AppError> {
    let row: Row = crate::sql::query_built(&format!("{SELECT} for update"))
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let action = Action::parse(&row.entity, &row.action)?;
    current.require(action.permission()).await?;
    // chi applica o annulla può non essere chi l'ha preparata: i campi riservati valgono per lui
    if row.action == "set_custom" {
        let seen = custom_fields::visible_values(current, row.entity.trim_end_matches('s')).await?;
        let hidden = |v: &Value| {
            v.as_object()
                .is_some_and(|m| m.keys().any(|k| !seen.contains(k)))
        };
        if row
            .items
            .0
            .iter()
            .any(|i| hidden(&i.before) || hidden(&i.after))
        {
            return Err(AppError::Forbidden(action.permission()));
        }
    }
    Ok((action, row))
}

async fn save(id: Uuid, status: &str, items: &[Item]) -> Result<BulkChange, AppError> {
    let column = if status == "applied" {
        "applied_at"
    } else {
        "undone_at"
    };
    let row: Row = crate::sql::query_built(&format!(
        "update bulk_change set status = $2, items = $3, {column} = (now() at time zone 'utc')
         where id = $1
         returning id, entity, action, payload, items, status, created_at, expires_at"
    ))
    .bind(id)
    .bind(status)
    .bind(Jsonb(items))
    .one()
    .await?;
    Ok(row.into())
}

/// Esegue un'anteprima ancora valida, solo sui suoi id: chi è cambiato dopo si salta. `origin` è
/// l'indirizzo dell'ente per i link degli avvisi (la richiesta di revisione con `notify`).
pub async fn apply(
    current: &CurrentAccount,
    origin: &str,
    id: Uuid,
) -> Result<BulkChange, AppError> {
    let (action, row) = locked(current, id).await?;
    if row.status != "preview" {
        return Err(AppError::InUse("bulk.not_preview"));
    }
    if row.expires_at < chrono::Utc::now().naive_utc() {
        return Err(AppError::InUse("bulk.expired"));
    }
    let ids: Vec<Uuid> = row.items.0.iter().map(|i| i.id).collect();
    let now = snapshot(action, &ids, &row.payload).await?;
    let mut items = Vec::with_capacity(ids.len());
    for item in row.items.0 {
        if item.outcome != "pending" {
            items.push(item);
            continue;
        }
        let current_value = now
            .iter()
            .find(|n| n.0 == item.id)
            .filter(|n| n.3)
            .map(|n| touched(action, &n.2, &item.after));
        if current_value.as_ref() != Some(&item.before) {
            items.push(skipped(item, "bulk.changed"));
            continue;
        }
        write(action, item.id, &item.after, &row.payload).await?;
        // l'avviso facoltativo della richiesta di revisione: chi non si raggiunge resta segnato
        let notify = action == Action::PersonRequestReview
            && row.payload.get("notify") == Some(&Value::Bool(true));
        let missed = notify && !data_reviews::notify(current, origin, item.id).await?;
        items.push(Item {
            outcome: "applied".into(),
            reason: missed.then(|| "data_review.not_notified".into()),
            ..item
        });
    }
    save(id, "applied", &items).await
}

/// Rimette i valori di prima dove il record è ancora come la modifica l'ha lasciato.
pub async fn undo(current: &CurrentAccount, id: Uuid) -> Result<BulkChange, AppError> {
    let (action, row) = locked(current, id).await?;
    // può toccare persone che chi annulla non vede: solo chi l'ha fatta, o chi le vede tutte
    let mine = laravel::db::table("bulk_change")
        .filter(laravel::db::col("id").eq(id) & laravel::db::col("account_id").eq(current.id))
        .exists()
        .await?;
    if !mine && !crate::permissions::everywhere(current.id, action.permission()).await? {
        return Err(AppError::Forbidden(action.permission()));
    }
    if row.status != "applied" {
        return Err(AppError::InUse("bulk.not_applied"));
    }
    let ids: Vec<Uuid> = row.items.0.iter().map(|i| i.id).collect();
    // per lo stato, l'annullo vuole il socio ancora aperto e lo stato dato ancora manuale
    let now = snapshot(action, &ids, &row.payload).await?;
    let mut items = Vec::with_capacity(ids.len());
    for item in row.items.0 {
        if item.outcome != "applied" {
            items.push(item);
            continue;
        }
        let current_value = now
            .iter()
            .find(|n| n.0 == item.id)
            .filter(|n| n.3)
            .map(|n| touched(action, &n.2, &item.after));
        if current_value.as_ref() != Some(&item.after) {
            items.push(skipped(item, "bulk.changed"));
            continue;
        }
        let undo = json!({ "reason": "annullo della modifica in massa" });
        write(action, item.id, &item.before, &undo).await?;
        items.push(Item {
            outcome: "undone".into(),
            ..item
        });
    }
    save(id, "undone", &items).await
}
