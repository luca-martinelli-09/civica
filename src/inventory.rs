//! Beni dell'ente (analisi M16, schema §5.10): categorie (bene singolo o a quantità per
//! variante), beni singoli con codice d'inventario stampato nel QR, ubicazione, stato e
//! condizione dagli elenchi di opzioni, manutenzioni; articoli a quantità con il disponibile
//! calcolato dalle consegne aperte. Stati, condizioni e tipi di consegna sono elenchi dell'ente
//! (`asset_statuses`, `asset_conditions`, `loan_kinds`) con il comportamento in `attrs.behavior`:
//! si creano alla prima occorrenza e l'ente li modifica come gli altri elenchi.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, row};

use crate::AppState;
use crate::actions::custom_fields;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, InventoryPolicy, OptionItem};
use crate::support::time::{from_naive, to_naive};

const ENTITY: &str = "asset";

fn invalid(why: impl Into<String>) -> AppError {
    AppError::AssetInvalid(why.into())
}

/// Elenchi predefiniti: codice, nome, voci (codice, etichetta, comportamento).
/// Voce predefinita: codice, etichetta, comportamento.
type Item = (&'static str, &'static str, &'static str);

const LISTS: [(&str, &str, &[Item]); 3] = [
    (
        "asset_statuses",
        "Stati dei beni",
        &[
            ("available", "Disponibile", "available"),
            ("on_loan", "Consegnato", "on_loan"),
            ("repair", "In riparazione", "repair"),
            ("lost", "Smarrito", "lost"),
            ("retired", "Dismesso", "retired"),
        ],
    ),
    (
        "asset_conditions",
        "Condizioni dei beni",
        &[
            ("new", "Nuovo", ""),
            ("good", "Buono", ""),
            ("to_check", "Da revisionare", ""),
            ("damaged", "Danneggiato", ""),
        ],
    ),
    (
        "loan_kinds",
        "Tipi di consegna",
        &[
            ("endowment", "Dotazione", "endowment"),
            ("free_loan", "Comodato gratuito", "free_loan"),
            ("rental", "Noleggio", "rental"),
            ("temporary", "Prestito temporaneo", "temporary"),
        ],
    ),
];

pub(crate) async fn ensure_lists(locale: &str) -> Result<(), AppError> {
    for (code, name, items) in LISTS {
        // SQL: `on conflict do nothing returning id`: le voci solo a chi crea l'elenco
        let list: Option<Uuid> = crate::sql::query(
            "insert into option_list (code, name_i18n) values ($1, jsonb_build_object($2::text, $3::text))
             on conflict (tenant_id, code) do nothing returning id",
        )
        .bind(code)
        .bind(locale)
        .bind(name).scalar_optional()
        .await?;
        // solo un elenco appena nato riceve le voci: quelle che l'ente ha tolto non tornano
        let Some(list) = list else { continue };
        for (sort, (item, label, behavior)) in items.iter().enumerate() {
            let attrs = if behavior.is_empty() {
                json!({})
            } else {
                json!({ "behavior": behavior })
            };
            create!(OptionItem {
                option_list_id: list,
                code: *item,
                label_i18n: json!({ locale: label }),
                sort: sort as i32,
                attrs,
            })
            .await?;
        }
    }
    Ok(())
}

/// La voce esiste ed è attiva nell'elenco.
pub(crate) async fn in_list(list: &str, code: &str) -> Result<bool, AppError> {
    Ok(items_of(list)
        .filter(col("i.code").eq(code) & col("i.active").eq(true))
        .exists()
        .await?)
}

/// Le voci dell'elenco `list` (`i`, con l'elenco `l`).
pub(crate) fn items_of(list: &str) -> db::Builder {
    db::table("option_item as i")
        .join("option_list as l", col("l.id").eq(col("i.option_list_id")))
        .filter(col("l.code").eq(list))
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct AssetOption {
    pub code: String,
    pub label: String,
    pub behavior: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AssetOptions {
    pub statuses: Vec<AssetOption>,
    pub conditions: Vec<AssetOption>,
    pub loan_kinds: Vec<AssetOption>,
}

/// Stati, condizioni e tipi di consegna dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-options", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = AssetOptions)))]
pub async fn options(current: CurrentAccount) -> Result<Json<AssetOptions>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_lists(locale).await?;
    let mut lists = vec![];
    for (code, _, _) in LISTS {
        lists.push(
            items_of(code)
                .select(["i.code"])
                .add_select([
                    db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')")
                        .alias("label"),
                    db::raw!("i.attrs ->> 'behavior'").alias("behavior"),
                ])
                .filter(col("i.active").eq(true))
                .order_by("i.sort")
                .order_by("i.code")
                .get::<AssetOption>()
                .await?,
        );
    }
    let [statuses, conditions, loan_kinds]: [Vec<AssetOption>; 3] = lists
        .try_into()
        .map_err(|_| AppError::Internal("elenchi".into()))?;
    Ok(Json(AssetOptions {
        statuses,
        conditions,
        loan_kinds,
    }))
}

#[derive(Serialize, Deserialize, db::FromRow, utoipa::ToSchema)]
pub struct AssetCategory {
    pub code: String,
    pub name: String,
    /// `item` (bene singolo) o `stock` (a quantità).
    pub mode: String,
    /// Elenco di opzioni delle varianti (le taglie), per gli articoli a quantità.
    #[serde(default)]
    pub variant_list: Option<String>,
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    pub id: Option<Uuid>,
}

fn yes() -> bool {
    true
}

/// Le categorie di bene. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-categories", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<AssetCategory>)))]
pub async fn categories(current: CurrentAccount) -> Result<Json<Vec<AssetCategory>>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = db::table("asset_category as c")
        .left_join(
            "option_list as l",
            col("l.id").eq(col("c.variant_option_list_id")),
        )
        .select(["c.id", "c.code"])
        .add_select([
            db::raw!("coalesce(c.name_i18n ->> {locale}, c.name_i18n ->> 'it')").alias("name"),
        ])
        .add_select(["c.mode", "l.code as variant_list", "c.active"])
        .order_by(col("c.active").desc())
        .order_by("name")
        .get()
        .await?;
    Ok(Json(rows))
}

/// Crea o aggiorna una categoria per codice. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/asset-categories", tag = "inventory", request_body = AssetCategory,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`asset.invalid`")))]
pub async fn save_category(
    current: CurrentAccount,
    Json(c): Json<AssetCategory>,
) -> Result<StatusCode, AppError> {
    if !["item", "stock"].contains(&c.mode.as_str()) || c.name.trim().is_empty() {
        return Err(invalid("categoria: nome e modo (singolo o a quantità)"));
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let list: Option<Uuid> = match c.variant_list.as_deref().filter(|l| !l.is_empty()) {
        Some(code) => Some(
            models::OptionList::query()
                .filter(models::OptionList::code.eq(code))
                .value(models::OptionList::id)
                .await?
                .ok_or_else(|| invalid(format!("elenco {code} sconosciuto")))?,
        ),
        None => None,
    };
    let locale = &current.tenant.default_locale;
    let assets = db::exists(
        db::table("asset").filter(col("asset.asset_category_id").eq(col("asset_category.id"))),
    );
    let stocks = db::exists(
        db::table("asset_stock")
            .filter(col("asset_stock.asset_category_id").eq(col("asset_category.id"))),
    );
    let used_as_other = models::AssetCategory::query()
        .filter(models::AssetCategory::code.eq(&c.code) & models::AssetCategory::mode.ne(&c.mode))
        .filter(assets | stocks)
        .exists()
        .await?;
    if used_as_other {
        return Err(invalid("una categoria con beni non cambia modo"));
    }
    // SQL: upsert che fonde il nome nella lingua con le altre lingue (jsonb)
    crate::sql::query(
        "insert into asset_category (code, name_i18n, mode, variant_option_list_id, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6)
         on conflict (tenant_id, code) do update
         set name_i18n = asset_category.name_i18n || excluded.name_i18n, mode = excluded.mode,
             variant_option_list_id = excluded.variant_option_list_id, active = excluded.active",
    )
    .bind(&c.code)
    .bind(locale)
    .bind(c.name.trim())
    .bind(&c.mode)
    .bind(list)
    .bind(c.active)
    .exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => invalid("codice della categoria"),
        _ => e.into(),
    })?;
    Ok(StatusCode::NO_CONTENT)
}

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

#[derive(Deserialize, utoipa::IntoParams)]
pub struct AssetQuery {
    /// Codice, nome o matricola.
    pub q: Option<String>,
    pub location: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    /// Solo i beni con la revisione entro 30 giorni o già passata.
    #[serde(default)]
    pub due: bool,
}

/// I beni singoli, con chi li ha in consegna. Permesso `person.read`.
#[utoipa::path(get, path = "/assets", tag = "inventory", params(AssetQuery), security(("session" = [])),
    responses((status = 200, body = Vec<AssetRow>)))]
pub async fn list(
    current: CurrentAccount,
    Query(q): Query<AssetQuery>,
) -> Result<Json<Vec<AssetRow>>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    // SQL: la revisione dall'ultima manutenzione (sottoquery ordinata) e le date del contratto
    let rows = crate::sql::query_built(&format!(
        "{ASSETS} where ($2::text is null or a.code ilike '%' || $2 || '%' or a.name ilike '%' || $2 || '%'
                          or a.serial_number ilike '%' || $2 || '%')
                    and ($3::text is null or a.location = $3) and ($4::text is null or c.code = $4)
                    and ($5::text is null or a.status = $5)
                    and (not $6 or (a.disposed_on is null
                         and (select m.next_due from asset_maintenance m where m.asset_id = a.id order by m.done_on desc, m.id desc limit 1) <= current_date + 30))
         order by a.code"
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
    .bind(q.due).all()
    .await?;
    let visible = custom_fields::visible_values(&current, ENTITY).await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| visible_custom(r, &visible))
            .collect(),
    ))
}

/// Le revisioni previste entro 14 giorni (o passate) vanno, una volta per revisione, nell'email a
/// chi gestisce l'inventario della sezione del bene (o di tutto l'ente). Solo l'ultima revisione di
/// ogni bene e solo i beni non dismessi (worker).
pub async fn send_maintenance_reminders() -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale"])
        .filter(col("status").eq("active"))
        .get()
        .await?;
    let mut sent = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = crate::tenancy::run(tenant, async || {
            // SQL: solo l'ultima manutenzione di ogni bene (sottoquery ordinata), giorni dell'ente
            let due: Vec<(Uuid, Uuid, String, NaiveDate)> = crate::sql::query(
                "select m.id, a.section_id, a.code || ' · ' || a.name, m.next_due
                 from asset_maintenance m join asset a on a.tenant_id = m.tenant_id and a.id = m.asset_id
                 where m.reminded_on is null and m.next_due <= current_date + 14 and a.disposed_on is null
                   and m.id = (select x.id from asset_maintenance x where x.asset_id = a.id
                               order by x.done_on desc, x.id desc limit 1)
                 order by m.next_due",
            ).all()
            .await?;
            let mut lists: std::collections::BTreeMap<(Option<Uuid>, String), Vec<String>> =
                Default::default();
            for (_, section, name, next_due) in &due {
                // SQL: CTE di chi gestisce l'inventario, della sezione o di tutto l'ente
                let managers: Vec<(Option<Uuid>, String)> = crate::sql::query(
                    "with holders as (
                         select a.person_id, a.email, ra.section_id
                         from role_assignment ra
                         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
                         join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id
                         where current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)
                           and a.status = 'active'
                           and ((r.is_system and r.key = 'admin')
                                or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id
                                           and rp.role_id = r.id and rp.permission = 'inventory.manage'))
                           and (ra.section_id = $1 or num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0))
                     select distinct person_id, email from holders
                     where section_id = $1 or not exists (select 1 from holders where section_id = $1)",
                )
                .bind(section).all()
                .await?;
                let line = format!("- {name} · entro il {}", next_due.format("%d/%m/%Y"));
                for manager in managers {
                    lists.entry(manager).or_default().push(line.clone());
                }
            }
            for ((person, email), lines) in lists {
                crate::messages::enqueue_email(
                    crate::messages::NewEmail {
                        person_id: person,
                        recipient: &email,
                        template: "asset-maintenance-due",
                        locale: &locale,
                        payload: serde_json::json!({"count": lines.len(), "list": lines.join("\n"), "tenant": tenant_name}),
                    },
                )
                .await?;
                sent += 1;
            }
            let ids: Vec<Uuid> = due.iter().map(|d| d.0).collect();
            models::AssetMaintenance::query()
                .filter(models::AssetMaintenance::id.is_in(ids))
                .update_values(values! { reminded_on: db::raw!("current_date") })
                .await?;
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "promemoria delle revisioni dei beni", one);
    }
    Ok(sent)
}

#[derive(Deserialize, utoipa::ToSchema)]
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
    pub disposed_on: Option<NaiveDate>,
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

fn clean(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// Nuovo bene singolo. Permesso `inventory.manage`.
#[utoipa::path(post, path = "/assets", tag = "inventory", request_body = AssetInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody, description = "`asset.invalid` (con `detail`)")))]
pub async fn create(
    current: CurrentAccount,
    Json(a): Json<AssetInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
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
        disposed_on: a.disposed_on.map(from_naive),
        disposal_reason: clean(&a.disposal_reason).map(str::to_owned),
    })
    .await
    .map_err(|e| code_error(e, &code))?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: asset.id }),
    ))
}

/// Modifica un bene. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/assets/{asset}", tag = "inventory", params(("asset" = Uuid, Path)), request_body = AssetInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(a): Json<AssetInput>,
) -> Result<StatusCode, AppError> {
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
            disposed_on: a.disposed_on.map(from_naive),
            disposal_reason: clean(&a.disposal_reason),
        })
        .await
        .map_err(|e| code_error(e, &code))?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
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

fn qr(text: &str, size: u32) -> Result<String, AppError> {
    Ok(qrcode::QrCode::new(text.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(size, size)
        .build())
}

/// Indirizzo stampato nel QR del bene: la scheda nel gestionale, col codice.
fn asset_url(headers: &HeaderMap, secure: bool, code: &str) -> String {
    format!(
        "{}/inventario/codice/{code}",
        crate::recovery::origin(headers, secure)
    )
}

/// Il bene per id o per codice (dal QR), con manutenzioni e storico delle consegne. Permesso
/// `person.read`.
#[utoipa::path(get, path = "/assets/{asset}", tag = "inventory", params(("asset" = String, Path, description = "id o codice")),
    security(("session" = [])), responses((status = 200, body = AssetDetail), (status = 404, body = ErrorBody)))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(key): Path<String>,
) -> Result<Json<AssetDetail>, AppError> {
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

#[derive(Serialize, utoipa::ToSchema)]
pub struct AssetLabel {
    pub code: String,
    pub name: String,
    pub qr_svg: String,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct LabelsQuery {
    /// Solo i beni di questa ubicazione; assente = tutti.
    pub location: Option<String>,
}

/// Le etichette da stampare, col QR di ogni bene. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-labels", tag = "inventory", params(LabelsQuery), security(("session" = [])),
    responses((status = 200, body = Vec<AssetLabel>)))]
pub async fn labels(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Query(q): Query<LabelsQuery>,
) -> Result<Json<Vec<AssetLabel>>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let location = q.location.as_deref().filter(|l| !l.is_empty());
    let rows: Vec<(String, String)> = db::table("asset")
        .select(["code", "name"])
        .filter(col("disposed_on").is_null())
        .filter(location.map(|l| col("location").eq(l)))
        .order_by("code")
        .get()
        .await?;
    rows.into_iter()
        .map(|(code, name)| {
            Ok(AssetLabel {
                qr_svg: qr(&asset_url(&headers, state.secure_cookies, &code), 80)?,
                code,
                name,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()
        .map(Json)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MaintenanceInput {
    pub done_on: NaiveDate,
    pub provider: Option<String>,
    pub cost_cents: Option<i64>,
    pub outcome: Option<String>,
    pub next_due: Option<NaiveDate>,
}

/// Registra una manutenzione o una revisione. Permesso `inventory.manage`.
#[utoipa::path(post, path = "/assets/{asset}/maintenance", tag = "inventory", params(("asset" = Uuid, Path)),
    request_body = MaintenanceInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn add_maintenance(
    current: CurrentAccount,
    Path(asset): Path<Uuid>,
    Json(m): Json<MaintenanceInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    if m.cost_cents.is_some_and(|c| c < 0) || m.next_due.is_some_and(|d| d < m.done_on) {
        return Err(invalid("costo e prossima revisione"));
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let done = create!(models::AssetMaintenance {
        asset_id: asset,
        done_on: from_naive(m.done_on),
        provider: clean(&m.provider).map(str::to_owned),
        cost_cents: m.cost_cents,
        outcome: clean(&m.outcome).map(str::to_owned),
        next_due: m.next_due.map(from_naive),
    })
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: done.id }),
    ))
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct StockRow {
    pub id: Uuid,
    pub category: String,
    pub category_name: String,
    pub section_id: Uuid,
    pub variant: String,
    pub location: String,
    pub quantity_total: i32,
    /// Totale meno le consegne aperte.
    pub quantity_available: i64,
}

/// Gli articoli a quantità, col disponibile. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-stocks", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<StockRow>)))]
pub async fn stocks(current: CurrentAccount) -> Result<Json<Vec<StockRow>>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = db::table("asset_stock as s")
        .join("asset_category as c", col("c.id").eq(col("s.asset_category_id")))
        .select(["s.id", "c.code as category"])
        .add_select([
            db::raw!("coalesce(c.name_i18n ->> {locale}, c.name_i18n ->> 'it')")
                .alias("category_name"),
        ])
        .add_select([
            "s.section_id",
            "s.variant",
            "s.location",
            "s.quantity_total",
        ])
        // il disponibile: il totale meno i pezzi delle consegne aperte
        .add_select([db::raw!(
            "s.quantity_total - coalesce((select sum(l.quantity) from asset_loan l
                                          where l.asset_stock_id = s.id and l.returned_on is null), 0)"
        )
        .alias("quantity_available")])
        .order_by("category_name")
        .order_by("s.variant")
        .order_by("s.location")
        .get()
        .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct StockInput {
    pub category: String,
    pub section_id: Uuid,
    #[serde(default)]
    pub variant: String,
    #[serde(default)]
    pub location: String,
    pub quantity_total: i32,
}

/// Crea o aggiorna la quantità di un articolo (categoria, sezione, variante, ubicazione); non
/// scende sotto quanto è in consegna. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/asset-stocks", tag = "inventory", request_body = StockInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn save_stock(
    current: CurrentAccount,
    Json(s): Json<StockInput>,
) -> Result<StatusCode, AppError> {
    if s.quantity_total < 0 {
        return Err(invalid("quantità"));
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let category = models::AssetCategory::first_where(models::AssetCategory::code.eq(&s.category))
        .await?
        .ok_or_else(|| invalid(format!("categoria {} sconosciuta", s.category)))?;
    if category.mode != "stock" {
        return Err(invalid("una categoria a beni singoli non ha quantità"));
    }
    let variant_ok = match category.variant_option_list_id {
        Some(list) => {
            OptionItem::query()
                .filter(OptionItem::option_list_id.eq(list) & OptionItem::code.eq(&s.variant))
                .exists()
                .await?
        }
        None => s.variant.is_empty(),
    };
    if !variant_ok {
        return Err(invalid(format!("variante {} fuori dall'elenco", s.variant)));
    }
    let location = s.location.trim();
    let lent: i64 = db::table("asset_loan as l")
        .join("asset_stock as s", col("s.id").eq(col("l.asset_stock_id")))
        .filter(
            col("s.asset_category_id").eq(category.id)
                & col("s.section_id").eq(s.section_id)
                & col("s.variant").eq(&s.variant)
                & col("s.location").eq(location)
                & col("l.returned_on").is_null(),
        )
        .sum("l.quantity")
        .await?
        .unwrap_or(0);
    if i64::from(s.quantity_total) < lent {
        return Err(invalid(format!("{lent} sono in consegna")));
    }
    models::AssetStock::upsert(
        [row!(models::AssetStock {
            asset_category_id: category.id,
            section_id: s.section_id,
            variant: &s.variant,
            location,
            quantity_total: s.quantity_total,
        })],
        (
            models::AssetStock::tenant_id,
            models::AssetStock::asset_category_id,
            models::AssetStock::section_id,
            models::AssetStock::variant,
            models::AssetStock::location,
        ),
        [models::AssetStock::quantity_total],
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
