//! Campi personalizzati fuori dagli handler della configurazione: definizioni, campi che un account
//! legge, valori controllati. Tre classi di riservatezza:
//! - `common`: lo vede chi vede la persona;
//! - `restricted`: solo chi ha uno dei ruoli indicati;
//! - `special` (art. 9 GDPR): in più il permesso `health_data.read`; valori cifrati con la chiave
//!   dell'ente e ogni lettura registrata nell'audit.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use laravel::db::{self, col, values};
use laravel::model::update;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::AppError;
use crate::models::{self, Person};
use crate::permissions::{HEALTH_DATA_READ, has};
use crate::sql::Fetch as _;

pub(crate) const SPECIAL_CONTEXT: &str = "person.custom_special";
const LABEL: &str = "coalesce(label_i18n ->> $1, label_i18n ->> 'it', (select value from jsonb_each_text(label_i18n) limit 1))";

pub(crate) fn valid_code(code: &str) -> Result<String, AppError> {
    let code = code.trim().to_lowercase();
    let ok = code
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(code)
    } else {
        Err(AppError::CodeInvalid)
    }
}

pub(crate) fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// Un testo `…_i18n` nuovo, in una lingua sola.
pub(crate) fn i18n(locale: &str, text: &str) -> Value {
    json!({ locale: text })
}

#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    laravel::prelude::Enum,
    sqlx::Type,
    utoipa::ToSchema,
)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Text,
    LongText,
    Number,
    Date,
    Boolean,
    Choice,
    MultiChoice,
}

#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    laravel::prelude::Enum,
    sqlx::Type,
    utoipa::ToSchema,
)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum PrivacyClass {
    Common,
    Restricted,
    Special,
}

/// Che cosa ne fa la famiglia nell'area riservata.
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    laravel::prelude::Enum,
    sqlx::Type,
    utoipa::ToSchema,
)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum PortalAccess {
    #[default]
    Hidden,
    Read,
    Edit,
}

#[derive(Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FieldDef {
    pub id: Uuid,
    pub group_id: Uuid,
    pub key: String,
    pub label: String,
    pub help: Option<String>,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub field_type: FieldType,
    pub option_list_id: Option<Uuid>,
    pub required: bool,
    pub privacy_class: PrivacyClass,
    /// Codici dei ruoli che vedono e modificano il campo (`restricted`, `special`).
    #[sqlx(json)]
    pub read_roles: Vec<String>,
    pub active: bool,
    /// Nell'area riservata: `hidden` (predefinito), `read` o `edit`.
    pub portal: PortalAccess,
}

/// I campi delle persone.
pub(crate) async fn defs(locale: &str) -> Result<Vec<FieldDef>, AppError> {
    defs_of(locale, "person").await
}

/// Le entità dei gruppi che valgono per `entity`: i gruppi `party` valgono per persone e
/// organizzazioni, e chiedendo `party` si hanno tutti e tre (la scheda dell'anagrafica).
pub(crate) fn scope(entity: &str) -> Vec<&str> {
    match entity {
        "person" | "organization" => vec![entity, "party"],
        "party" => vec!["person", "organization", "party"],
        other => vec![other],
    }
}

/// I campi di un'entità: `person`, `organization`, `party` (vedi [`scope`]), `relationship` (i
/// rapporti con l'ente) o `asset` (i beni).
pub(crate) async fn defs_of(locale: &str, entity: &str) -> Result<Vec<FieldDef>, AppError> {
    // SQL: il query builder non legge il jsonb in un `Vec`
    Ok(crate::sql::query_built(&format!(
        "select d.id, d.group_id, d.key, {LABEL} as label,
                coalesce(d.help_i18n ->> $1, d.help_i18n ->> 'it') as help, d.type, d.option_list_id, d.required,
                d.privacy_class, d.read_roles, d.active, d.portal
         from custom_field_def d join custom_field_group g on g.tenant_id = d.tenant_id and g.id = d.group_id
         where g.entity = any($2)
         order by d.sort, d.key"
    ))
    .bind(locale)
    .bind(scope(entity)).all()
    .await?)
}

/// I valori dei campi di un'entità diversa dalla persona, controllati: solo campi che l'account
/// può leggere, attivi e della forma giusta (`null` toglie il valore). Niente dati particolari:
/// quelli stanno solo sulle persone, cifrati.
pub(crate) async fn checked(
    current: &CurrentAccount,
    entity: &str,
    values: &Map<String, Value>,
) -> Result<Map<String, Value>, AppError> {
    let all = defs_of(&current.tenant.default_locale, entity).await?;
    let visible = readable(current.id, all).await?;
    let items = list_items().await?;
    let mut out = Map::new();
    for (key, value) in values {
        let f = visible
            .iter()
            .find(|f| &f.key == key && f.privacy_class != PrivacyClass::Special)
            .ok_or(AppError::Forbidden("custom.field"))?;
        if !f.active || !check_value(f, value, &items) {
            return Err(AppError::CustomValueInvalid);
        }
        out.insert(key.clone(), value.clone());
    }
    Ok(out)
}

/// I valori che l'account può vedere, fra quelli di un'entità diversa dalla persona.
pub(crate) async fn visible_values(
    current: &CurrentAccount,
    entity: &str,
) -> Result<HashSet<String>, AppError> {
    let all = defs_of(&current.tenant.default_locale, entity).await?;
    Ok(readable(current.id, all)
        .await?
        .into_iter()
        .filter(|f| f.privacy_class != PrivacyClass::Special)
        .map(|f| f.key)
        .collect())
}

pub(crate) async fn list_items() -> Result<HashMap<Uuid, Vec<String>>, AppError> {
    Ok(models::OptionItem::query()
        .filter(models::OptionItem::active.eq(true))
        .get()
        .await?
        .into_iter()
        .fold(HashMap::new(), |mut acc, i| {
            acc.entry(i.option_list_id).or_default().push(i.code);
            acc
        }))
}

/// Campi che l'account può leggere e scrivere: comuni per tutti, riservati e particolari solo
/// con uno dei ruoli indicati, i particolari anche con `health_data.read`.
pub(crate) async fn readable(account: Uuid, all: Vec<FieldDef>) -> Result<Vec<FieldDef>, AppError> {
    let roles: Vec<String> = db::table("role_assignment as ra")
        .join(
            "role as r",
            col("r.tenant_id").eq(col("ra.tenant_id")) & col("r.id").eq(col("ra.role_id")),
        )
        .filter(col("ra.account_id").eq(account))
        .filter(db::raw!(
            "(now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)"
        ))
        .distinct()
        .pluck("r.key")
        .await?;
    let health = has(account, HEALTH_DATA_READ).await?;
    Ok(all
        .into_iter()
        .filter(|f| match f.privacy_class {
            PrivacyClass::Common => true,
            PrivacyClass::Restricted => f.read_roles.iter().any(|r| roles.contains(r)),
            PrivacyClass::Special => health && f.read_roles.iter().any(|r| roles.contains(r)),
        })
        .collect())
}

/// Il valore ha la forma giusta per il campo? (`null` = togliere il valore.)
pub(crate) fn check_value(f: &FieldDef, v: &Value, items: &HashMap<Uuid, Vec<String>>) -> bool {
    let in_list = |code: &str| {
        f.option_list_id
            .and_then(|l| items.get(&l))
            .is_some_and(|codes| codes.iter().any(|c| c == code))
    };
    match (f.field_type, v) {
        (_, Value::Null) => !f.required,
        (FieldType::Text, Value::String(s)) => s.chars().count() <= 200,
        (FieldType::LongText, Value::String(s)) => s.chars().count() <= 5000,
        (FieldType::Number, Value::Number(_)) | (FieldType::Boolean, Value::Bool(_)) => true,
        (FieldType::Date, Value::String(s)) => NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok(),
        (FieldType::Choice, Value::String(s)) => in_list(s),
        (FieldType::MultiChoice, Value::Array(list)) => {
            list.iter().all(|c| c.as_str().is_some_and(in_list))
        }
        _ => false,
    }
}

/// I dati particolari della persona, decifrati.
pub(crate) async fn special_values(
    state: &AppState,
    tenant: Uuid,
    person: &Person,
) -> Result<Map<String, Value>, AppError> {
    match &person.custom_special_enc {
        None => Ok(Map::new()),
        Some(enc) => {
            let plain = crypto::decrypt(&state.master_key, tenant, SPECIAL_CONTEXT, enc).await?;
            serde_json::from_slice(&plain).map_err(|e| AppError::Internal(e.to_string()))
        }
    }
}

/// Controlla e scrive i valori dei campi di una persona: solo campi che l'account può leggere,
/// attivi e della forma giusta; `null` toglie il valore. I particolari vanno cifrati.
pub(crate) async fn save_person(
    state: &AppState,
    current: &CurrentAccount,
    person: Uuid,
    values: Map<String, Value>,
) -> Result<(), AppError> {
    let all = defs(&current.tenant.default_locale).await?;
    let visible = readable(current.id, all).await?;
    let items = list_items().await?;
    let mut common = Map::new();
    let mut special = Map::new();
    for (key, value) in values {
        let f = visible
            .iter()
            .find(|f| f.key == key)
            .ok_or(AppError::Forbidden("custom.field"))?;
        if !f.active || !check_value(f, &value, &items) {
            return Err(AppError::CustomValueInvalid);
        }
        let target = if f.privacy_class == PrivacyClass::Special {
            &mut special
        } else {
            &mut common
        };
        target.insert(key, value);
    }
    write(state, current.tenant.id, person, common, special).await
}

/// Scrive valori già controllati: i comuni nel jsonb della persona (`null` toglie la chiave), i
/// particolari cifrati con la chiave dell'ente.
pub(crate) async fn write(
    state: &AppState,
    tenant: Uuid,
    person: Uuid,
    common: Map<String, Value>,
    special: Map<String, Value>,
) -> Result<(), AppError> {
    if !common.is_empty() {
        // le chiavi con null si tolgono, le altre si sostituiscono
        let common = Value::Object(common);
        let updated = Person::query()
            .filter(Person::id.eq(person) & Person::deleted_at.is_null())
            .update_values(values! { custom: db::raw!("jsonb_strip_nulls(custom || {common})") })
            .await?;
        if updated == 0 {
            return Err(AppError::NotFound);
        }
    }
    if !special.is_empty() {
        let mut current_values =
            special_values(state, tenant, &Person::find_or_fail(person).await?).await?;
        for (k, v) in special {
            if v.is_null() {
                current_values.remove(&k);
            } else {
                current_values.insert(k, v);
            }
        }
        let plain =
            serde_json::to_vec(&current_values).map_err(|e| AppError::Internal(e.to_string()))?;
        let enc = crypto::encrypt(&state.master_key, tenant, SPECIAL_CONTEXT, &plain).await?;
        update!(Person::query().filter(Person::id.eq(person)) {
            custom_special_enc: enc,
        })
        .await?;
    }
    Ok(())
}
