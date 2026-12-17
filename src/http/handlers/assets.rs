//! Beni singoli (analisi M16, schema §5.10): codice d'inventario stampato nel QR, ubicazione, stato
//! e condizione dagli elenchi di opzioni, campi personalizzati, manutenzioni e storico delle
//! consegne.

use crate::actions::media::{self, Collection};
use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::NaiveDate;
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::actions::custom_fields;
use crate::actions::inventory::{ensure_lists, in_list, invalid};
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, InventoryPolicy};
use crate::pagination::{Page, PageQuery};
use crate::support::time::to_naive;

const ENTITY: &str = "asset";

pub use crate::actions::data::assets::{AssetRow, LoanHistory};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AssetQuery {
    /// Codice, nome o matricola.
    #[param(nullable)]
    pub q: Option<String>,
    #[param(nullable)]
    pub location: Option<String>,
    #[param(nullable)]
    pub category: Option<String>,
    #[param(nullable)]
    pub status: Option<String>,
    /// Solo i beni con la revisione entro 30 giorni o già passata.
    #[serde(default)]
    pub due: bool,
    #[param(nullable)]
    pub condition: Option<String>,
    #[param(nullable)]
    pub section_id: Option<Uuid>,
    /// Consegnati (o no) a qualcuno.
    #[param(nullable)]
    pub on_loan: Option<bool>,
    /// Dismessi (o no).
    #[param(nullable)]
    pub disposed: Option<bool>,
    /// Filtri chiesti vuoti, coi nomi separati da virgola: `location`.
    #[param(nullable)]
    pub empty: Option<String>,
    /// `code` (predefinito), `name`, `location`, `status`, `holder`; `-` davanti per l'inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// I beni singoli, con chi li ha in consegna, a pagine. Permesso `person.read`.
#[utoipa::path(get, path = "/assets", tag = "inventory", params(AssetQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<AssetRow>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<AssetQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<AssetRow>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let empty = crate::pagination::empty_filters(q.empty.as_deref(), &["location"])?;
    let (rows, total) = crate::actions::data::assets::list(
        &current.tenant.default_locale,
        &crate::actions::data::assets::AssetFilters {
            q: q.q.as_deref(),
            location: q.location.as_deref().filter(|s| !s.is_empty()),
            category: q.category.as_deref().filter(|s| !s.is_empty()),
            status: q.status.as_deref().filter(|s| !s.is_empty()),
            due: q.due,
            condition: q.condition.as_deref().filter(|s| !s.is_empty()),
            section_id: q.section_id,
            on_loan: q.on_loan,
            disposed: q.disposed,
            without_location: !empty.is_empty(),
            sort: q.sort.as_deref(),
        },
        &page,
    )
    .await?;
    let visible = custom_fields::visible_values(&current, ENTITY).await?;
    Ok(Json(
        page.wrap(
            rows.into_iter()
                .map(|r| visible_custom(r, &visible))
                .collect(),
            total,
        ),
    ))
}
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AssetInput {
    /// Assente = proposto dalla categoria (es. `CLA-0007`).
    pub code: Option<String>,
    pub name: String,
    pub category: String,
    pub section_id: Uuid,
    pub serial_number: Option<String>,
    pub location: Option<String>,
    pub status: String,
    pub condition: String,
    /// Solo i campi da cambiare; `null` toglie il valore. Valgono i campi dei gruppi di tutti i
    /// beni e di quelli della categoria.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub custom: Map<String, Value>,
    #[serde(default)]
    pub accessories: Vec<String>,
    #[schema(value_type = Option<Object>)]
    pub acquisition: Option<Value>,
    pub value_cents: Option<i64>,
    #[schema(value_type = Option<NaiveDate>)]
    pub disposed_on: Option<laravel::time::civil::Date>,
    pub disposal_reason: Option<String>,
}

/// Provenienza: `{"kind": "purchase|donation|grant", "supplier"?, "date"?}`.
fn acquisition_ok(v: &Value) -> bool {
    let text = |k: &str| {
        v.get(k)
            .is_none_or(|x| x.is_null() || x.as_str().is_some_and(|s| s.len() <= 200))
    };
    let date = v.get("date").and_then(Value::as_str);
    v.get("kind")
        .and_then(Value::as_str)
        .is_some_and(|k| ["purchase", "donation", "grant"].contains(&k))
        && text("supplier")
        && date.is_none_or(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok())
}

/// Categoria (a beni singoli), stato e condizione dagli elenchi: si controllano prima di scrivere.
async fn check_asset(a: &AssetInput) -> Result<Uuid, AppError> {
    if a.name.trim().is_empty() || a.value_cents.is_some_and(|v| v < 0) {
        return Err(invalid("nome e valore"));
    }
    if a.acquisition.as_ref().is_some_and(|v| !acquisition_ok(v)) {
        return Err(invalid("provenienza"));
    }
    if !in_list("asset_statuses", &a.status).await?
        || !in_list("asset_conditions", &a.condition).await?
    {
        return Err(invalid("stato o condizione fuori dagli elenchi"));
    }
    let category = models::AssetCategory::first_where(models::AssetCategory::code.eq(&a.category))
        .await?
        .ok_or_else(|| invalid(format!("categoria {} sconosciuta", a.category)))?;
    if category.mode != "item" {
        return Err(invalid("una categoria a quantità non ha beni singoli"));
    }
    Ok(category.id)
}

/// I valori dei campi personalizzati, controllati come quelli dei rapporti; in più un campo di un
/// gruppo legato a un'altra categoria non prende valori.
async fn checked_custom(
    current: &CurrentAccount,
    category: Uuid,
    values: &Map<String, Value>,
) -> Result<Value, AppError> {
    let custom = custom_fields::checked(current, ENTITY, values).await?;
    let elsewhere = crate::actions::data::assets::keys_of_other_categories(category).await?;
    if custom
        .iter()
        .any(|(k, v)| !v.is_null() && elsewhere.contains(k))
    {
        return Err(AppError::CustomValueInvalid);
    }
    Ok(Value::Object(custom))
}

fn accessories(a: &AssetInput) -> Value {
    json!(
        a.accessories
            .iter()
            .map(|x| x.trim())
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
    )
}

/// Solo i valori dei campi che l'account può vedere.
fn visible_custom(row: AssetRow, visible: &std::collections::HashSet<String>) -> AssetRow {
    let custom = match row.custom {
        Value::Object(m) => m.into_iter().filter(|(k, _)| visible.contains(k)).collect(),
        _ => Map::new(),
    };
    AssetRow {
        custom: Value::Object(custom),
        ..row
    }
}

/// Il prossimo codice libero della categoria: prime tre lettere e un numero.
async fn next_code(category: &str) -> Result<String, AppError> {
    let prefix: String = category
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(3)
        .collect::<String>()
        .to_uppercase();
    let last = crate::actions::data::assets::last_number(&prefix).await?;
    Ok(format!("{prefix}-{:04}", last.unwrap_or(0) + 1))
}

/// Il codice doppio o fuori forma, dai vincoli del database.
fn code_error(e: laravel::Error, code: &str) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => invalid(format!("codice {code} già usato")),
        Some(db) if db.is_check_violation() => invalid("codice: maiuscole, cifre e trattini"),
        _ => e.into(),
    }
}

pub(crate) fn clean(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// Nuovo bene singolo. Permesso `inventory.manage`.
#[utoipa::path(post, path = "/assets", tag = "inventory", request_body = AssetInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`asset.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<AssetInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    ensure_lists(&current.tenant.default_locale).await?;
    let category = check_asset(&a).await?;
    let mut custom = checked_custom(&current, category, &a.custom).await?;
    // come `jsonb_strip_nulls`: i valori dei campi non sono oggetti, basta il primo livello
    if let Value::Object(fields) = &mut custom {
        fields.retain(|_, v| !v.is_null());
    }
    let code = match clean(&a.code) {
        Some(c) => c.to_uppercase(),
        None => next_code(&a.category).await?,
    };
    let asset = create!(models::Asset {
        asset_category_id: category,
        section_id: a.section_id,
        code: &code,
        name: a.name.trim(),
        serial_number: clean(&a.serial_number).map(str::to_owned),
        location: clean(&a.location).map(str::to_owned),
        status: &a.status,
        condition: &a.condition,
        custom,
        accessories: accessories(&a),
        acquisition: a.acquisition.clone(),
        value_cents: a.value_cents,
        disposed_on: a.disposed_on,
        disposal_reason: clean(&a.disposal_reason).map(str::to_owned),
    })
    .await
    .map_err(|e| code_error(e, &code))?;
    Ok(Created(Saved { id: asset.id }))
}

/// Modifica un bene. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/assets/{asset}", tag = "inventory", params(("asset" = Uuid, Path)), request_body = AssetInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(a): Valid<AssetInput>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    let category = check_asset(&a).await?;
    let custom = checked_custom(&current, category, &a.custom).await?;
    let code = clean(&a.code)
        .map(str::to_uppercase)
        .ok_or_else(|| invalid("codice"))?;
    // i campi personalizzati si fondono con quelli che ci sono nella stessa istruzione
    let done = models::Asset::query()
        .filter(models::Asset::id.eq(id))
        .update_values(values! {
            asset_category_id: category,
            section_id: a.section_id,
            code: &code,
            name: a.name.trim(),
            serial_number: clean(&a.serial_number),
            location: clean(&a.location),
            status: &a.status,
            condition: &a.condition,
            custom: db::raw!("jsonb_strip_nulls(custom || {custom})"),
            accessories: accessories(&a),
            acquisition: a.acquisition.clone(),
            value_cents: a.value_cents,
            disposed_on: a.disposed_on,
            disposal_reason: clean(&a.disposal_reason),
        })
        .await
        .map_err(|e| code_error(e, &code))?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Maintenance {
    pub id: Uuid,
    pub done_on: NaiveDate,
    pub provider: Option<String>,
    pub cost_cents: Option<i64>,
    pub outcome: Option<String>,
    pub next_due: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AssetDetail {
    pub asset: AssetRow,
    pub maintenance: Vec<Maintenance>,
    pub loans: Vec<LoanHistory>,
    /// Il QR del codice: indirizzo della scheda, per aprirla o consegnare dal telefono.
    pub qr_svg: String,
    pub url: String,
}

pub(crate) fn qr(text: &str, size: u32) -> Result<String, AppError> {
    Ok(qrcode::QrCode::new(text.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(size, size)
        .build())
}

/// Indirizzo stampato nel QR del bene: la scheda nel gestionale, col codice.
pub(crate) fn asset_url(headers: &HeaderMap, secure: bool, code: &str) -> String {
    format!(
        "{}/inventario/codice/{code}",
        crate::tenancy::origin(headers, secure)
    )
}

/// Il bene per id o per codice (dal QR), con manutenzioni e storico delle consegne. Permesso
/// `person.read`.
#[utoipa::path(get, path = "/assets/{asset}", tag = "inventory", params(("asset" = String, Path, description = "id o codice")),
    security(("session" = [])), responses((status = 200, body = AssetDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(key): Params<String>,
) -> laravel::Result<Json<AssetDetail>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let by_id = key.parse::<Uuid>().ok();
    let asset = crate::actions::data::assets::find(&current.tenant.default_locale, by_id, &key)
        .await?
        .ok_or(AppError::NotFound)?;
    let visible = custom_fields::visible_values(&current, ENTITY).await?;
    let asset = visible_custom(asset, &visible);
    let maintenance = models::AssetMaintenance::query()
        .filter(models::AssetMaintenance::asset_id.eq(asset.id))
        .order_by(models::AssetMaintenance::done_on.desc())
        .get()
        .await?
        .into_iter()
        .map(|m| Maintenance {
            id: m.id,
            done_on: to_naive(m.done_on),
            provider: m.provider,
            cost_cents: m.cost_cents,
            outcome: m.outcome,
            next_due: m.next_due.map(to_naive),
        })
        .collect();
    let loans = crate::actions::data::assets::loans(asset.id).await?;
    let url = asset_url(&headers, state.secure_cookies, &asset.code);
    Ok(Json(AssetDetail {
        qr_svg: qr(&url, 120)?,
        url,
        asset,
        maintenance,
        loans,
    }))
}

/// Elimina un bene mai consegnato né inventariato, con manutenzioni e file. Permesso `inventory.manage`.
#[utoipa::path(delete, path = "/assets/{asset}", tag = "inventory", params(("asset" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`asset.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    removals::refuse_if_linked("asset_maintenance", "asset_id", id, "asset.in_use").await?;
    removals::remove("asset", id, "asset.in_use").await?;
    media::clear(Collection::AssetFiles, id).await?;
    Ok(NoContent)
}
