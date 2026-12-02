//! Elenchi di opzioni e campi personalizzati (analisi §17.6): l'ente aggiunge "Sa nuotare" o la
//! scheda sanitaria senza sviluppo. Tre classi di riservatezza:
//! - `common`: lo vede chi vede la persona;
//! - `restricted`: solo chi ha uno dei ruoli indicati;
//! - `special` (art. 9 GDPR): in più il permesso `health_data.read`; valori cifrati con la chiave
//!   dell'ente e ogni lettura registrata nell'audit.

use crate::sql::Fetch as _;
use std::collections::{HashMap, HashSet};

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{Relation as _, create, update};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, CustomFieldGroupPolicy, OptionListPolicy, Person};
use crate::permissions::{HEALTH_DATA_READ, PERSON_WRITE, STRUCTURE_MANAGE, has};

const SPECIAL_CONTEXT: &str = "person.custom_special";
const LABEL: &str = "coalesce(label_i18n ->> $1, label_i18n ->> 'it', (select value from jsonb_each_text(label_i18n) limit 1))";

fn valid_code(code: &str) -> Result<String, AppError> {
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

fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

// ───────────────────────── Elenchi di opzioni ─────────────────────────

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct OptionItem {
    pub code: String,
    pub label: String,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OptionList {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub items: Vec<OptionItem>,
}

/// Elenchi di opzioni dell'ente con le voci, in ordine. Permesso `person.read`.
#[utoipa::path(get, path = "/option-lists", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<OptionList>)))]
pub async fn option_lists(current: CurrentAccount) -> Result<Json<Vec<OptionList>>, AppError> {
    current.authorize(OptionListPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let lists = models::OptionList::query()
        .with(models::OptionList::items.query(|items| {
            items
                .order_by(models::OptionItem::sort)
                .order_by(models::OptionItem::code)
        }))
        .order_by(models::name_in(locale).asc())
        .get()
        .await?;
    let label = |texts: &Value| {
        [locale.as_str(), "it"]
            .into_iter()
            .find_map(|key| texts.get(key)?.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let rows = lists
        .into_iter()
        .map(|l| OptionList {
            id: l.id,
            name: models::localized(&l.name_i18n, locale).unwrap_or_default(),
            items: l
                .items
                .iter()
                .map(|i| OptionItem {
                    code: i.code.clone(),
                    label: label(&i.label_i18n),
                    active: i.active,
                })
                .collect(),
            code: l.code,
        })
        .collect();
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OptionListInput {
    pub code: String,
    pub name: String,
    /// Nell'ordine voluto. Le voci tolte si disattivano: lo storico resta leggibile.
    pub items: Vec<OptionItem>,
}

async fn save_items(list: Uuid, locale: &str, items: &[OptionItem]) -> Result<(), AppError> {
    let mut seen = HashSet::new();
    for (sort, item) in items.iter().enumerate() {
        let code = valid_code(&item.code)?;
        let label = item.label.trim();
        if label.is_empty() {
            return Err(AppError::NameRequired);
        }
        if !seen.insert(code.clone()) {
            return Err(AppError::CodeTaken);
        }
        // SQL: upsert che fonde le etichette con quelle già salvate (`label_i18n || excluded.label_i18n`)
        crate::sql::query(
            "insert into option_item (option_list_id, code, label_i18n, sort, active)
             values ($1, $2, jsonb_build_object($3::text, $4::text), $5, $6)
             on conflict (tenant_id, option_list_id, code) do update
             set label_i18n = option_item.label_i18n || excluded.label_i18n, sort = excluded.sort, active = excluded.active",
        )
        .bind(list)
        .bind(&code)
        .bind(locale)
        .bind(label)
        .bind(sort as i32)
        .bind(item.active).exec()
        .await?;
    }
    let codes: Vec<String> = seen.into_iter().collect();
    update!(models::OptionItem::query()
        .filter(models::OptionItem::option_list_id.eq(list))
        .filter(models::OptionItem::code.is_not_in(&codes)) {
        active: false,
    })
    .await?;
    Ok(())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FieldSaved {
    pub id: Uuid,
}

/// Nuovo elenco di opzioni. Permesso `structure.manage`.
#[utoipa::path(post, path = "/option-lists", tag = "structure", request_body = OptionListInput,
    security(("session" = [])),
    responses((status = 201, body = FieldSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_option_list(
    current: CurrentAccount,
    Json(input): Json<OptionListInput>,
) -> Result<(StatusCode, Json<FieldSaved>), AppError> {
    let code = valid_code(&input.code)?;
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::NameRequired);
    }
    current.authorize(OptionListPolicy::create, ()).await?;
    let locale = current.tenant.default_locale.clone();
    let id = create!(models::OptionList {
        code,
        name_i18n: i18n(&locale, name),
    })
    .await
    .map_err(db_error)?
    .id;
    save_items(id, &locale, &input.items).await?;
    Ok((StatusCode::CREATED, Json(FieldSaved { id })))
}

/// Modifica nome e voci di un elenco. Permesso `structure.manage`.
#[utoipa::path(put, path = "/option-lists/{option_list}", tag = "structure", params(("option_list" = Uuid, Path)),
    request_body = OptionListInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_option_list(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<OptionListInput>,
) -> Result<StatusCode, AppError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::NameRequired);
    }
    let mut list = models::OptionList::find_or_fail(id).await?;
    current.authorize(OptionListPolicy::update, &list).await?;
    let locale = current.tenant.default_locale.clone();
    let mut name_i18n = list.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(locale.clone(), name.into());
    }
    update!(list { name_i18n }).await?;
    save_items(id, &locale, &input.items).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Un testo `…_i18n` nuovo, in una lingua sola.
fn i18n(locale: &str, text: &str) -> Value {
    json!({ locale: text })
}

// ───────────────────────── Campi ─────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema)]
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

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum PrivacyClass {
    Common,
    Restricted,
    Special,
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
    pub read_roles: Vec<String>,
    pub active: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FieldGroup {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// Solo per i beni: il codice della categoria a cui vale il gruppo; assente = tutte.
    pub asset_category: Option<String>,
    pub fields: Vec<FieldDef>,
}

/// I campi delle persone.
pub(crate) async fn defs(locale: &str) -> Result<Vec<FieldDef>, AppError> {
    defs_of(locale, "person").await
}

/// I campi di un'entità: `person`, `relationship` (i rapporti con l'ente) o `asset` (i beni).
pub(crate) async fn defs_of(locale: &str, entity: &str) -> Result<Vec<FieldDef>, AppError> {
    // SQL: `read_roles` è un array di testo, che il query builder non legge
    Ok(crate::sql::query_built(&format!(
        "select d.id, d.group_id, d.key, {LABEL} as label,
                coalesce(d.help_i18n ->> $1, d.help_i18n ->> 'it') as help, d.type, d.option_list_id, d.required,
                d.privacy_class, d.read_roles, d.active
         from custom_field_def d join custom_field_group g on g.tenant_id = d.tenant_id and g.id = d.group_id
         where g.entity = $2
         order by d.sort, d.key"
    ))
    .bind(locale)
    .bind(entity).all()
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
    let visible = readable(current, all).await?;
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
    Ok(readable(current, all)
        .await?
        .into_iter()
        .filter(|f| f.privacy_class != PrivacyClass::Special)
        .map(|f| f.key)
        .collect())
}

async fn list_items() -> Result<HashMap<Uuid, Vec<String>>, AppError> {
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

#[derive(Deserialize, utoipa::IntoParams)]
pub struct EntityQuery {
    /// `person` (predefinito), `relationship` o `asset`.
    pub entity: Option<String>,
}

/// Gruppi e campi personalizzati delle persone, dei rapporti o dei beni (definizioni, senza
/// valori). Permesso `person.read`.
#[utoipa::path(get, path = "/custom-fields", tag = "structure", params(EntityQuery), security(("session" = [])),
    responses((status = 200, body = Vec<FieldGroup>)))]
pub async fn fields(
    current: CurrentAccount,
    axum::extract::Query(q): axum::extract::Query<EntityQuery>,
) -> Result<Json<Vec<FieldGroup>>, AppError> {
    let entity = q.entity.unwrap_or_else(|| "person".into());
    current
        .authorize(CustomFieldGroupPolicy::view_any, ())
        .await?;
    let locale = &current.tenant.default_locale;
    let category = db::table("asset_category as c")
        .select(["c.code"])
        .filter(col("c.id").eq(col("custom_field_group.asset_category_id")));
    let groups: Vec<(Uuid, String, String, Option<String>)> = db::table("custom_field_group")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select([category.alias("asset_category")])
        .filter(col("entity").eq(&entity) & col("active").eq(true))
        .order_by("sort")
        .order_by("name")
        .get()
        .await?;
    let all = defs_of(locale, &entity).await?;
    Ok(Json(
        groups
            .into_iter()
            .map(|(id, code, name, asset_category)| FieldGroup {
                fields: all.iter().filter(|f| f.group_id == id).cloned().collect(),
                id,
                code,
                name,
                asset_category,
            })
            .collect(),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct FieldGroupInput {
    pub code: String,
    pub name: String,
    /// `person` (predefinito), `relationship` o `asset`.
    #[serde(default = "person")]
    pub entity: String,
    /// Solo per i beni: il codice della categoria a cui vale il gruppo; assente = tutte.
    pub asset_category: Option<String>,
}

fn person() -> String {
    "person".into()
}

/// Nuovo gruppo di campi delle persone (es. "Scheda sanitaria"). Permesso `structure.manage`.
#[utoipa::path(post, path = "/custom-field-groups", tag = "structure", request_body = FieldGroupInput,
    security(("session" = [])),
    responses((status = 201, body = FieldSaved), (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_group(
    current: CurrentAccount,
    Json(input): Json<FieldGroupInput>,
) -> Result<(StatusCode, Json<FieldSaved>), AppError> {
    let code = valid_code(&input.code)?;
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::NameRequired);
    }
    let category = input.asset_category.as_deref().filter(|c| !c.is_empty());
    if !["person", "relationship", "asset"].contains(&input.entity.as_str())
        || (category.is_some() && input.entity != "asset")
    {
        return Err(AppError::CustomValueInvalid);
    }
    current
        .authorize(CustomFieldGroupPolicy::create, ())
        .await?;
    let category: Option<Uuid> = match category {
        Some(c) => Some(
            db::table("asset_category")
                .filter(col("code").eq(c))
                .value("id")
                .await?
                .ok_or(AppError::NotFound)?,
        ),
        None => None,
    };
    let id = create!(models::CustomFieldGroup {
        code,
        name_i18n: i18n(&current.tenant.default_locale, name),
        entity: input.entity,
        asset_category_id: category,
    })
    .await
    .map_err(db_error)?
    .id;
    Ok((StatusCode::CREATED, Json(FieldSaved { id })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct FieldInput {
    pub group_id: Uuid,
    /// Chiave stabile nei valori; non si cambia dopo la creazione.
    pub key: String,
    pub label: String,
    pub help: Option<String>,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    pub option_list_id: Option<Uuid>,
    #[serde(default)]
    pub required: bool,
    pub privacy_class: PrivacyClass,
    #[serde(default)]
    pub read_roles: Vec<String>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn check_field(f: &FieldInput) -> Result<(String, String), AppError> {
    let key = f.key.trim().to_lowercase();
    let key_ok = key.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !key_ok {
        return Err(AppError::CodeInvalid);
    }
    let label = f.label.trim();
    if label.is_empty() {
        return Err(AppError::NameRequired);
    }
    let needs_list = matches!(f.field_type, FieldType::Choice | FieldType::MultiChoice);
    if needs_list != f.option_list_id.is_some() {
        return Err(AppError::FieldListMismatch);
    }
    Ok((key, label.to_owned()))
}

/// I dati particolari (cifrati) stanno solo sulle persone.
async fn special_only_on_people(group: Uuid, class: PrivacyClass) -> Result<(), AppError> {
    let entity = models::CustomFieldGroup::query()
        .filter(models::CustomFieldGroup::id.eq(group))
        .value(models::CustomFieldGroup::entity)
        .await?;
    if class == PrivacyClass::Special && entity.as_deref() != Some("person") {
        return Err(AppError::CustomValueInvalid);
    }
    Ok(())
}

/// Nuovo campo personalizzato. Permesso `structure.manage`.
#[utoipa::path(post, path = "/custom-fields", tag = "structure", request_body = FieldInput,
    security(("session" = [])),
    responses((status = 201, body = FieldSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `custom.list_mismatch`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`: chiave già usata")))]
pub async fn create_field(
    current: CurrentAccount,
    Json(f): Json<FieldInput>,
) -> Result<(StatusCode, Json<FieldSaved>), AppError> {
    let (key, label) = check_field(&f)?;
    current.require(STRUCTURE_MANAGE).await?;
    special_only_on_people(f.group_id, f.privacy_class).await?;
    let locale = &current.tenant.default_locale;
    let help = f.help.as_deref().map(str::trim).filter(|h| !h.is_empty());
    // SQL: `read_roles` è un array di testo; l'ordine è il successivo del gruppo
    let id = crate::sql::query(
        "insert into custom_field_def (group_id, key, label_i18n, help_i18n, type, option_list_id, required,
                                       privacy_class, read_roles, active,
                                       sort)
         values ($1, $2, jsonb_build_object($3::text, $4::text),
                 case when $5::text is null then null else jsonb_build_object($3::text, $5::text) end,
                 $6, $7, $8, $9, $10, $11,
                 (select coalesce(max(sort), 0) + 1 from custom_field_def where group_id = $1))
         returning id",
    )
    .bind(f.group_id)
    .bind(key)
    .bind(locale)
    .bind(label)
    .bind(help)
    .bind(f.field_type)
    .bind(f.option_list_id)
    .bind(f.required)
    .bind(f.privacy_class)
    .bind(&f.read_roles)
    .bind(f.active).scalar_one()
    .await
    .map_err(db_error)?;
    Ok((StatusCode::CREATED, Json(FieldSaved { id })))
}

/// Modifica un campo (la chiave e il tipo restano: i valori già salvati non cambiano forma).
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/custom-fields/{custom_field}", tag = "structure", params(("custom_field" = Uuid, Path)),
    request_body = FieldInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_field(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(f): Json<FieldInput>,
) -> Result<StatusCode, AppError> {
    let (_, label) = check_field(&f)?;
    current.require(STRUCTURE_MANAGE).await?;
    let group: Uuid = db::table("custom_field_def")
        .filter(col("id").eq(id))
        .value("group_id")
        .await?
        .ok_or(AppError::NotFound)?;
    special_only_on_people(group, f.privacy_class).await?;
    let locale = &current.tenant.default_locale;
    let help = f.help.as_deref().map(str::trim).filter(|h| !h.is_empty());
    // SQL: `read_roles` è un array di testo; etichetta e aiuto si fondono nei jsonb
    let updated = crate::sql::query(
        "update custom_field_def set label_i18n = label_i18n || jsonb_build_object($2::text, $3::text),
                help_i18n = case when $4::text is null then help_i18n - $2
                                 else coalesce(help_i18n, '{}') || jsonb_build_object($2::text, $4::text) end,
                required = $5, privacy_class = $6, read_roles = $7, active = $8, option_list_id = coalesce($9, option_list_id)
         where id = $1",
    )
    .bind(id)
    .bind(locale)
    .bind(label)
    .bind(help)
    .bind(f.required)
    .bind(f.privacy_class)
    .bind(&f.read_roles)
    .bind(f.active)
    .bind(f.option_list_id).exec()
    .await
    .map_err(db_error)?
    ;
    if updated == 0 {
        Err(AppError::NotFound)
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

// ───────────────────────── Valori della persona ─────────────────────────

/// Campi che l'account può leggere e scrivere: comuni per tutti, riservati e particolari solo
/// con uno dei ruoli indicati, i particolari anche con `health_data.read`.
pub(crate) async fn readable(
    current: &CurrentAccount,
    all: Vec<FieldDef>,
) -> Result<Vec<FieldDef>, AppError> {
    let roles: Vec<String> = db::table("role_assignment as ra")
        .join(
            "role as r",
            col("r.tenant_id").eq(col("ra.tenant_id")) & col("r.id").eq(col("ra.role_id")),
        )
        .filter(col("ra.account_id").eq(current.id))
        .filter(db::raw!(
            "current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)"
        ))
        .distinct()
        .pluck("r.key")
        .await?;
    let health = has(current.id, HEALTH_DATA_READ).await?;
    Ok(all
        .into_iter()
        .filter(|f| match f.privacy_class {
            PrivacyClass::Common => true,
            PrivacyClass::Restricted => f.read_roles.iter().any(|r| roles.contains(r)),
            PrivacyClass::Special => health && f.read_roles.iter().any(|r| roles.contains(r)),
        })
        .collect())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CustomValues {
    /// Valori dei campi leggibili, per chiave.
    #[schema(value_type = Object)]
    pub values: Map<String, Value>,
    /// Chiavi dei campi che l'account non può vedere: l'interfaccia mostra "riservato".
    pub hidden: Vec<String>,
}

async fn special_values(
    state: &AppState,
    current: &CurrentAccount,
    person: Uuid,
) -> Result<Map<String, Value>, AppError> {
    let enc = Person::query()
        .filter(Person::id.eq(person))
        .first()
        .await?
        .ok_or(AppError::NotFound)?
        .custom_special_enc;
    match enc {
        None => Ok(Map::new()),
        Some(enc) => {
            let plain =
                crypto::decrypt(&state.master_key, current.tenant.id, SPECIAL_CONTEXT, &enc)
                    .await?;
            serde_json::from_slice(&plain).map_err(|e| AppError::Internal(e.to_string()))
        }
    }
}

/// Valori dei campi personalizzati di una persona. La lettura di dati particolari resta
/// nell'audit. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/custom", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = CustomValues), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn person_values(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<CustomValues>, AppError> {
    current
        .authorize(models::PersonPolicy::view_any, ())
        .await?;
    let all = defs(&current.tenant.default_locale).await?;
    let all_keys: Vec<String> = all.iter().map(|f| f.key.clone()).collect();
    let visible = readable(&current, all).await?;
    let common: Map<String, Value> = Person::query()
        .filter(Person::id.eq(person))
        .value(Person::custom)
        .await?
        .ok_or(AppError::NotFound)?
        .as_object()
        .cloned()
        .unwrap_or_default();
    let special_keys: Vec<&str> = visible
        .iter()
        .filter(|f| f.privacy_class == PrivacyClass::Special)
        .map(|f| f.key.as_str())
        .collect();
    let special = if special_keys.is_empty() {
        Map::new()
    } else {
        special_values(&state, &current, person).await?
    };
    let mut values = Map::new();
    for f in &visible {
        let source = if f.privacy_class == PrivacyClass::Special {
            &special
        } else {
            &common
        };
        if let Some(v) = source.get(&f.key) {
            values.insert(f.key.clone(), v.clone());
        }
    }
    let read_special: Vec<&&str> = special_keys
        .iter()
        .filter(|k| values.contains_key(**k))
        .collect();
    if !read_special.is_empty() {
        db::table("audit_log")
            .insert(values! {
                account_id: current.id,
                action: "read",
                entity: "person",
                entity_id: person,
                after: json!({ "special_fields": read_special }),
            })
            .await?;
    }
    let visible_keys: HashSet<&str> = visible.iter().map(|f| f.key.as_str()).collect();
    Ok(Json(CustomValues {
        values,
        hidden: all_keys
            .into_iter()
            .filter(|k| !visible_keys.contains(k.as_str()))
            .collect(),
    }))
}

/// Il valore ha la forma giusta per il campo? (`null` = togliere il valore.)
fn check_value(f: &FieldDef, v: &Value, items: &HashMap<Uuid, Vec<String>>) -> bool {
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CustomUpdate {
    /// Solo i campi da cambiare; `null` toglie il valore.
    #[schema(value_type = Object)]
    pub values: Map<String, Value>,
}

/// Salva valori dei campi personalizzati. Si scrivono solo i campi che l'account può leggere.
/// Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{person}/custom", tag = "persons", params(("person" = Uuid, Path)),
    request_body = CustomUpdate, security(("session" = [])),
    responses((status = 204, description = "Salvati"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`: campo riservato")))]
pub async fn update_person_values(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(update): Json<CustomUpdate>,
) -> Result<StatusCode, AppError> {
    current.require(PERSON_WRITE).await?;
    let all = defs(&current.tenant.default_locale).await?;
    let visible = readable(&current, all).await?;
    let items = list_items().await?;
    let mut common = Map::new();
    let mut special = Map::new();
    for (key, value) in update.values {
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
        let mut current_values = special_values(&state, &current, person).await?;
        for (k, v) in special {
            if v.is_null() {
                current_values.remove(&k);
            } else {
                current_values.insert(k, v);
            }
        }
        let plain =
            serde_json::to_vec(&current_values).map_err(|e| AppError::Internal(e.to_string()))?;
        let enc = crypto::encrypt(
            &state.master_key,
            current.tenant.id,
            SPECIAL_CONTEXT,
            &plain,
        )
        .await?;
        update!(Person::query().filter(Person::id.eq(person)) {
            custom_special_enc: enc,
        })
        .await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
