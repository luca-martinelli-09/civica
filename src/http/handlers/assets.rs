//! Beni singoli (analisi M16, schema §5.10): codice d'inventario stampato nel QR, ubicazione, stato
//! e condizione dagli elenchi di opzioni, campi personalizzati, manutenzioni e storico delle
//! consegne.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::NaiveDate;
use laravel::db::{self, col, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::actions::custom_fields;
use crate::actions::inventory::{ensure_lists, in_list, invalid};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, InventoryPolicy};
use crate::pagination::{Page, PageQuery};
use crate::sql::Fetch as _;
use crate::support::time::to_naive;

const ENTITY: &str = "asset";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetRow {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub category: String,
    pub category_name: String,
    pub section_id: Uuid,
    pub serial_number: Option<String>,
    pub location: Option<String>,
    pub status: String,
    pub condition: String,
    /// Valori dei campi personalizzati che l'account può vedere, per chiave.
    #[schema(value_type = Object)]
    pub custom: Value,
    /// Accessori compresi, proposti a ogni consegna.
    #[sqlx(json)]
    pub accessories: Vec<String>,
    #[schema(value_type = Option<Object>)]
    pub acquisition: Option<Value>,
    pub value_cents: Option<i64>,
    pub disposed_on: Option<NaiveDate>,
    pub disposal_reason: Option<String>,
    /// Chi lo ha in consegna adesso.
    pub holder_name: Option<String>,
    pub holder_person_id: Option<Uuid>,
    /// Prossima revisione prevista: quella dell'ultima manutenzione registrata.
    pub next_due: Option<NaiveDate>,
}

const ASSETS: &str = "select a.id, a.code, a.name, c.code as category,
        coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it') as category_name, a.section_id, a.serial_number,
        a.location, a.status, a.condition, a.custom, a.accessories, a.acquisition, a.value_cents, a.disposed_on, a.disposal_reason,
        coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name, p.id as holder_person_id,
        (select m.next_due from asset_maintenance m where m.asset_id = a.id order by m.done_on desc, m.id desc limit 1) as next_due
     from asset a
     join asset_category c on c.tenant_id = a.tenant_id and c.id = a.asset_category_id
     left join asset_loan l on l.tenant_id = a.tenant_id and l.asset_id = a.id and l.returned_on is null
     left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
     left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id";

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
    /// `code` (predefinito), `name`, `location`, `status`, `holder`; `-` davanti per l'inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

#[derive(sqlx::FromRow)]
struct CountedAsset {
    #[sqlx(flatten)]
    row: AssetRow,
    total: i64,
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
    let order = crate::actions::ledger::order_by(
        q.sort.as_deref(),
        "code",
        &[
            ("code", "a.code"),
            ("name", "lower(a.name)"),
            ("location", "lower(a.location)"),
            ("status", "a.status"),
            (
                "holder",
                "lower(coalesce(p.last_name || ' ' || p.first_name, o.name))",
            ),
        ],
        "a.code, a.id",
    )?;
    // SQL: la revisione dall'ultima manutenzione (sottoquery ordinata) e le date del contratto;
    // l'ordine viene dall'elenco ammesso di `order_by`; conteggio a finestra
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "{} where ($2::text is null or a.code ilike '%' || $2 || '%' or a.name ilike '%' || $2 || '%'
                          or a.serial_number ilike '%' || $2 || '%')
                    and ($3::text is null or a.location = $3) and ($4::text is null or c.code = $4)
                    and ($5::text is null or a.status = $5)
                    and (not $6 or (a.disposed_on is null
                         and (select m.next_due from asset_maintenance m where m.asset_id = a.id order by m.done_on desc, m.id desc limit 1) <= (now() at time zone 'Europe/Rome')::date + 30))
                    and ($7::text is null or a.condition = $7)
                    and ($8::uuid is null or a.section_id = $8)
                    and ($9::bool is null or $9 = (l.id is not null))
                    and ($10::bool is null or $10 = (a.disposed_on is not null))
         order by {order} limit $11 offset $12",
        ASSETS.replacen("select ", "select count(*) over () as total, ", 1)
    ))
    .bind(&current.tenant.default_locale)
    .bind(
        q.q.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(crate::actions::persons::like_escape),
    )
    .bind(q.location.as_deref().filter(|s| !s.is_empty()))
    .bind(q.category.as_deref().filter(|s| !s.is_empty()))
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.due)
    .bind(q.condition.as_deref().filter(|s| !s.is_empty()))
    .bind(q.section_id)
    .bind(q.on_loan)
    .bind(q.disposed)
    .bind(limit)
    .bind(offset)
        },
        |r: &CountedAsset| r.total,
    )
    .await?;
    let visible = custom_fields::visible_values(&current, ENTITY).await?;
    Ok(Json(
        page.wrap(
            rows.into_iter()
                .map(|r| visible_custom(r.row, &visible))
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
    let elsewhere: Vec<String> = db::table("custom_field_def as d")
        .join("custom_field_group as g", col("g.id").eq(col("d.group_id")))
        .filter(col("g.entity").eq("asset") & col("g.asset_category_id").ne(category))
        .pluck("d.key")
        .await?;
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
    // SQL: il numero dal codice con un'espressione regolare
    let last: Option<i32> = crate::sql::query(
        "select max(substring(code from '^' || $1 || '-([0-9]+)$')::int) from asset",
    )
    .bind(&prefix)
    .scalar_one()
    .await?;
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct LoanHistory {
    pub id: Uuid,
    pub holder_name: String,
    pub person_id: Option<Uuid>,
    pub kind: String,
    pub starts_on: NaiveDate,
    pub due_on: Option<NaiveDate>,
    pub returned_on: Option<NaiveDate>,
    pub condition_out: Option<String>,
    pub condition_in: Option<String>,
    pub signed_received_on: Option<NaiveDate>,
    #[sqlx(json)]
    pub accessories: Vec<String>,
    /// Accessori non ancora rientrati dopo la restituzione.
    #[sqlx(json)]
    pub accessories_missing: Vec<String>,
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
    // SQL: la stessa lettura dell'elenco (`ASSETS`)
    let asset: AssetRow =
        crate::sql::query_built(&format!("{ASSETS} where a.id = $2 or a.code = upper($3)"))
            .bind(&current.tenant.default_locale)
            .bind(by_id)
            .bind(&key)
            .optional()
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
    // SQL: chi l'ha avuto (persona o organizzazione) e le date del contratto
    let loans = crate::sql::query(
        "select l.id, coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name, l.person_id, l.kind,
                l.starts_on, l.due_on, l.returned_on, l.condition_out, l.condition_in, l.signed_received_on,
                l.accessories, l.accessories_missing
         from asset_loan l
         left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
         left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id
         where l.asset_id = $1 order by l.starts_on desc, l.created_at desc",
    )
    .bind(asset.id).all()
    .await?;
    let url = asset_url(&headers, state.secure_cookies, &asset.code);
    Ok(Json(AssetDetail {
        qr_svg: qr(&url, 120)?,
        url,
        asset,
        maintenance,
        loans,
    }))
}
