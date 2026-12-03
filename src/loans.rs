//! Consegne dei beni (analisi M16): un bene singolo o pezzi di un articolo a quantità a una
//! persona o a un'organizzazione, col tipo dall'elenco `loan_kinds`, le date, la condizione e gli
//! accessori; la cauzione è un addebito con natura "deposito cauzionale" (non un'entrata); il
//! verbale si compone dal modello `verbale-consegna`. Gli avvisi elencano le consegne scadute e
//! quelle di chi ha lasciato il corso o non è più socio. Permesso `loan.manage`.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};

use crate::AppState;
use crate::actions::inventory::{ensure_lists, in_list, items_of};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, AssetLoan, Enrollment, InventoryPolicy};
use crate::support::time::from_naive;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::AssetInvalid(why.into())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanInput {
    pub asset_id: Option<Uuid>,
    pub asset_stock_id: Option<Uuid>,
    #[serde(default = "one")]
    pub quantity: i32,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Codice dell'elenco `loan_kinds`.
    pub kind: String,
    pub enrollment_id: Option<Uuid>,
    pub starts_on: Option<NaiveDate>,
    pub due_on: Option<NaiveDate>,
    pub condition_out: Option<String>,
    #[serde(default)]
    pub accessories: Vec<String>,
    /// Cauzione da versare: diventa un addebito con natura "deposito cauzionale".
    pub deposit_cents: Option<i64>,
    pub note: Option<String>,
}

fn one() -> i32 {
    1
}

/// Consegna un bene. Un bene singolo è consegnato a una persona alla volta e solo se è
/// disponibile; un articolo a quantità solo entro i pezzi disponibili. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans", tag = "inventory", request_body = LoanInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody, description = "`asset.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`asset.on_loan`")))]
pub async fn create(
    current: CurrentAccount,
    Json(l): Json<LoanInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let id = insert(&l, current.id, &current.tenant.default_locale).await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Registra la consegna con i controlli di disponibilità; la usano anche gli import.
pub(crate) async fn insert(
    l: &LoanInput,
    account_id: Uuid,
    locale: &str,
) -> Result<Uuid, AppError> {
    if l.asset_id.is_some() == l.asset_stock_id.is_some()
        || l.person_id.is_some() == l.organization_id.is_some()
        || l.quantity < 1
        || (l.asset_id.is_some() && l.quantity != 1)
        || l.deposit_cents.is_some_and(|d| d < 0)
    {
        return Err(invalid(
            "un bene o un articolo, a una persona o a un'organizzazione",
        ));
    }
    let starts = l.starts_on.unwrap_or(crate::tenancy::today().await?);
    if l.due_on.is_some_and(|d| d < starts) {
        return Err(invalid("restituzione prima della consegna"));
    }
    ensure_lists(locale).await?;
    if !in_list("loan_kinds", &l.kind).await? {
        return Err(invalid("tipo di consegna fuori dall'elenco"));
    }
    // la sezione proprietaria dà l'entità che incassa la cauzione
    let (section, condition) = if let Some(asset) = l.asset_id {
        let asset = models::Asset::query()
            .filter(models::Asset::id.eq(asset))
            .lock_for_update()
            .first()
            .await?
            .ok_or(AppError::NotFound)?;
        let behavior: Option<String> = items_of("asset_statuses")
            .filter(col("i.code").eq(&asset.status))
            .select([db::raw!("i.attrs ->> 'behavior'").alias("behavior")])
            .first::<Option<String>>()
            .await?
            .flatten();
        if behavior.as_deref() == Some("on_loan") {
            return Err(AppError::AssetOnLoan);
        }
        if asset.disposed_on.is_some()
            || matches!(behavior.as_deref(), Some("repair" | "lost" | "retired"))
        {
            return Err(invalid("il bene non è disponibile"));
        }
        (asset.section_id, Some(asset.condition))
    } else {
        // i pezzi fuori si contano sotto il lucchetto dell'articolo
        let stock = models::AssetStock::query()
            .filter(models::AssetStock::id.eq(l.asset_stock_id.ok_or(AppError::NotFound)?))
            .lock_for_update()
            .first()
            .await?
            .ok_or(AppError::NotFound)?;
        let lent: i64 = AssetLoan::query()
            .filter(AssetLoan::asset_stock_id.eq(stock.id) & AssetLoan::returned_on.is_null())
            .sum(AssetLoan::quantity)
            .await?
            .unwrap_or(0);
        let available = i64::from(stock.quantity_total) - lent;
        if available < i64::from(l.quantity) {
            return Err(invalid(format!("ne restano {available}")));
        }
        (stock.section_id, None)
    };
    let condition_out = l.condition_out.clone().or(condition);
    if let Some(c) = &condition_out
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco"));
    }
    let deposit = match l.deposit_cents.filter(|d| *d > 0) {
        Some(amount) => {
            let person = l
                .person_id
                .ok_or_else(|| invalid("la cauzione si chiede a una persona"))?;
            let entity = models::Section::find_or_fail(section)
                .await?
                .legal_entity_id;
            let charge = create!(models::Charge {
                legal_entity_id: entity,
                section_id: section,
                person_id: person,
                source: "loan",
                description: "Cauzione",
                fiscal_year: starts.year() as i16,
                list_amount_cents: amount,
                revenue_nature_code: "security_deposit",
                created_by_account_id: account_id,
            })
            .await?
            .id;
            create!(models::Installment {
                charge_id: charge,
                seq: 1_i16,
                due_date: from_naive(starts),
                amount_cents: amount,
            })
            .await?;
            Some(charge)
        }
        None => None,
    };
    // un bene già fuori lo ferma l'indice unico delle consegne aperte
    let id = create!(AssetLoan {
        asset_id: l.asset_id,
        asset_stock_id: l.asset_stock_id,
        quantity: l.quantity,
        person_id: l.person_id,
        organization_id: l.organization_id,
        kind: &l.kind,
        enrollment_id: l.enrollment_id,
        starts_on: from_naive(starts),
        due_on: l.due_on.map(from_naive),
        condition_out,
        accessories: json!(
            l.accessories
                .iter()
                .map(|a| a.trim())
                .filter(|a| !a.is_empty())
                .collect::<Vec<_>>()
        ),
        deposit_charge_id: deposit,
        note: l
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
        by_account_id: account_id,
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::AssetOnLoan,
        _ => e.into(),
    })?
    .id;
    if let Some(asset) = l.asset_id {
        set_status(asset, "on_loan").await?;
    }
    Ok(id)
}

/// Lo stato del bene passa alla prima voce col comportamento dato, se l'elenco ne ha una.
pub(crate) async fn set_status(asset: Uuid, behavior: &str) -> Result<(), AppError> {
    let status: Option<String> = items_of("asset_statuses")
        .filter(col("i.active").eq(true) & db::raw!("i.attrs ->> 'behavior' = {behavior}"))
        .select(["i.code"])
        .order_by("i.sort")
        .first()
        .await?;
    if let Some(status) = status {
        update!(models::Asset::query().filter(models::Asset::id.eq(asset)) { status }).await?;
    }
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanReturnInput {
    pub returned_on: Option<NaiveDate>,
    pub condition_in: Option<String>,
    pub note: Option<String>,
    /// Accessori della consegna che non rientrano adesso: restano negli avvisi.
    #[serde(default)]
    pub missing_accessories: Vec<String>,
}

/// Restituzione: il bene torna disponibile con la condizione al rientro. La cauzione si rende
/// come gli altri incassi (rimborso o credito). Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/return", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = LoanReturnInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn give_back(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(r): Json<LoanReturnInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    if let Some(c) = &r.condition_in
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco"));
    }
    let loan = AssetLoan::find(id).await?.ok_or(AppError::NotFound)?;
    let accessories = loan.accessory_list();
    if let Some(odd) = r
        .missing_accessories
        .iter()
        .find(|a| !accessories.contains(a))
    {
        return Err(invalid(format!(
            "{odd} non è fra gli accessori della consegna"
        )));
    }
    // restituita una volta sola: la condizione sta nella stessa istruzione che scrive
    let returned = r.returned_on.map(from_naive);
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let done = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::returned_on.is_null())
        .filter(db::raw!("coalesce({returned}, current_date) >= starts_on"))
        .update_values(values! {
            returned_on: db::raw!("coalesce({returned}, current_date)"),
            condition_in: &r.condition_in,
            note: db::raw!("coalesce(note || E'\\n', '') || coalesce({note}, '')"),
            accessories_missing: json!(r.missing_accessories),
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    if let Some(asset) = loan.asset_id {
        set_status(asset, "available").await?;
        if let Some(c) = &r.condition_in {
            update!(models::Asset::query().filter(models::Asset::id.eq(asset)) { condition: c })
                .await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AccessoriesBack {
    /// Gli accessori mancanti che sono rientrati.
    pub accessories: Vec<String>,
}

/// Rientro di accessori mancanti di una consegna già restituita, con la data nella nota.
/// Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/accessories", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = AccessoriesBack, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn accessories_back(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(a): Json<AccessoriesBack>,
) -> Result<StatusCode, AppError> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let mut loan = AssetLoan::query()
        .filter(AssetLoan::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let missing = loan.missing_list();
    if a.accessories.is_empty() || a.accessories.iter().any(|x| !missing.contains(x)) {
        return Err(invalid("accessori non mancanti in questa consegna"));
    }
    let left: Vec<&String> = missing
        .iter()
        .filter(|x| !a.accessories.contains(x))
        .collect();
    let today = crate::tenancy::today().await?;
    let note = loan.note_with(&format!(
        "Rientrati il {}: {}",
        today.format("%d/%m/%Y"),
        a.accessories.join(", ")
    ));
    update!(loan {
        accessories_missing: json!(left),
        note,
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanHandover {
    /// Chi lo riceve adesso.
    pub person_id: Uuid,
    /// Tipo della nuova consegna; predefinito quello di prima.
    pub kind: Option<String>,
    pub enrollment_id: Option<Uuid>,
    pub due_on: Option<NaiveDate>,
    /// Condizione vista al passaggio: chiude la consegna di prima e apre la nuova.
    pub condition: Option<String>,
    pub deposit_cents: Option<i64>,
}

/// Passaggio diretto a un'altra persona (da un allievo all'altro): chiude la consegna di oggi con la
/// condizione vista e ne apre una nuova con gli stessi accessori, con i controlli di sempre. La
/// cauzione di prima resta di chi l'ha versata e si rende come gli altri incassi.
/// Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/handover", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = LoanHandover, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn handover(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(h): Json<LoanHandover>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let mut loan = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::returned_on.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if loan.person_id == Some(h.person_id) {
        return Err(invalid("è già suo"));
    }
    let to = models::Person::find(h.person_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(c) = &h.condition
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco"));
    }
    let today = crate::tenancy::today().await?;
    let note = loan.note_with(&format!("Passato a {} {}", to.first_name, to.last_name));
    let accessories = loan.accessory_list();
    let (asset, stock, quantity, kind) = (
        loan.asset_id,
        loan.asset_stock_id,
        loan.quantity,
        loan.kind.clone(),
    );
    let condition_in = h.condition.clone().or(loan.condition_out.clone());
    update!(loan {
        returned_on: from_naive(today),
        condition_in,
        note,
    })
    .await?;
    if let Some(asset) = asset {
        set_status(asset, "available").await?;
    }
    let new = insert(
        &LoanInput {
            asset_id: asset,
            asset_stock_id: stock,
            quantity,
            person_id: Some(h.person_id),
            organization_id: None,
            kind: h.kind.unwrap_or(kind),
            enrollment_id: h.enrollment_id,
            starts_on: Some(today),
            due_on: h.due_on,
            condition_out: h.condition,
            accessories,
            deposit_cents: h.deposit_cents,
            note: Some("Passaggio diretto dalla consegna precedente".into()),
        },
        current.id,
        &current.tenant.default_locale,
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: new }),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanDamage {
    /// Cosa è danneggiato o mancante.
    pub description: String,
    pub amount_cents: i64,
}

/// Addebito dei danni (o di un accessorio perso) a chi ha avuto il bene: un addebito con natura
/// «rimborso spese» nella sezione del bene, dovuto subito, e la nota sulla consegna.
/// [S] natura da far rivedere a un commercialista. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/damage", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = LoanDamage, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn damage(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(d): Json<LoanDamage>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    let what = d.description.trim();
    if what.is_empty() || what.chars().count() > 200 || d.amount_cents <= 0 {
        return Err(invalid("descrizione e importo dei danni"));
    }
    current.authorize(InventoryPolicy::lend, ()).await?;
    let (person, section, item): (Option<Uuid>, Uuid, String) = db::table("asset_loan as l")
        .left_join("asset as a", col("a.id").eq(col("l.asset_id")))
        .left_join("asset_stock as s", col("s.id").eq(col("l.asset_stock_id")))
        .select(["l.person_id"])
        .add_select([
            db::raw!("coalesce(a.section_id, s.section_id)").alias("section_id"),
            db::raw!("coalesce(a.code || ' ' || a.name, 'articolo')").alias("item"),
        ])
        .filter(col("l.id").eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let person = person.ok_or_else(|| invalid("i danni si addebitano a una persona"))?;
    let today = crate::tenancy::today().await?;
    let entity = models::Section::find_or_fail(section)
        .await?
        .legal_entity_id;
    let charge = crate::booking_shares::charge(
        "loan",
        entity,
        section,
        person,
        &format!("Danni · {item}: {what}"),
        today,
        d.amount_cents,
        "reimbursement",
        Some(current.id),
    )
    .await?;
    let line = format!("Addebitati i danni il {}: {what}", today.format("%d/%m/%Y"));
    AssetLoan::query()
        .filter(AssetLoan::id.eq(id))
        .update_values(values! { note: db::raw!("coalesce(note || E'\\n', '') || {line}") })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: charge }),
    ))
}

/// Segna che la copia firmata del verbale è tornata in segreteria. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/signed", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn signed(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let done = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::signed_received_on.is_null())
        .update_values(values! { signed_received_on: db::raw!("current_date") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Loan {
    pub id: Uuid,
    pub asset_id: Option<Uuid>,
    pub asset_stock_id: Option<Uuid>,
    /// Il bene o l'articolo (con la variante).
    pub item: String,
    pub code: Option<String>,
    pub quantity: i32,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub holder_name: String,
    pub kind: String,
    pub kind_label: String,
    pub starts_on: NaiveDate,
    pub due_on: Option<NaiveDate>,
    pub returned_on: Option<NaiveDate>,
    pub condition_out: Option<String>,
    pub condition_in: Option<String>,
    #[sqlx(json)]
    pub accessories: Vec<String>,
    /// Accessori non ancora rientrati dopo la restituzione.
    #[sqlx(json)]
    pub accessories_missing: Vec<String>,
    pub deposit_cents: Option<i64>,
    /// La cauzione risulta versata.
    pub deposit_paid: bool,
    pub signed_received_on: Option<NaiveDate>,
    pub note: Option<String>,
    /// Perché è negli avvisi: `overdue`, `left_course`, `not_member`, `missing_accessories` (in
    /// lettura).
    #[sqlx(json)]
    pub alerts: Vec<String>,
}

/// Le consegne con i motivi d'avviso: scaduta; ritirato dal corso (l'iscrizione della consegna o,
/// senza, tutte le sue iscrizioni chiuse dopo la consegna); non più socio dopo la consegna.
/// `$1` è la lingua, `$2` gli stati di chi frequenta (`Enrollment::ATTENDING`).
const LOANS: &str = "select l.id, l.asset_id, l.asset_stock_id,
        coalesce(a.name, coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it') || coalesce(' ' || nullif(s.variant, ''), '')) as item,
        a.code, l.quantity, l.person_id, l.organization_id,
        coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name, l.kind,
        coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
                  join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                  where ol.code = 'loan_kinds' and i.code = l.kind), l.kind) as kind_label,
        l.starts_on, l.due_on, l.returned_on, l.condition_out, l.condition_in, l.accessories,
        l.accessories_missing, ch.list_amount_cents as deposit_cents,
        coalesce((select sum(pa.amount_cents) from installment it join payment_allocation pa on pa.installment_id = it.id
                  join payment py on py.id = pa.payment_id and py.status = 'succeeded'
                  where it.charge_id = ch.id), 0) >= coalesce(ch.list_amount_cents, 1) as deposit_paid,
        l.signed_received_on, l.note,
        to_jsonb(array_remove(array[
            case when l.returned_on is null and l.due_on < current_date then 'overdue' end,
            case when l.returned_on is null and l.person_id is not null and (
                     exists (select 1 from enrollment e where e.id = l.enrollment_id
                             and (e.status in ('withdrawn', 'transferred') or e.ended_on <= current_date))
                  or (l.enrollment_id is null
                      and exists (select 1 from enrollment e where e.person_id = l.person_id
                                  and (e.status = 'withdrawn' or e.ended_on is not null)
                                  and coalesce(e.ended_on, e.withdrawn_at::date) >= l.starts_on)
                      and not exists (select 1 from enrollment e where e.person_id = l.person_id
                                      and e.status = any($2)
                                      and (e.ended_on is null or e.ended_on > current_date))))
                 then 'left_course' end,
            case when l.returned_on is null and l.person_id is not null
                  and exists (select 1 from membership m where m.person_id = l.person_id and m.ended_on >= l.starts_on)
                  and not exists (select 1 from membership m where m.person_id = l.person_id
                                  and (m.ended_on is null or m.ended_on > current_date))
                 then 'not_member' end,
            case when jsonb_array_length(l.accessories_missing) > 0 then 'missing_accessories' end], null)) as alerts
     from asset_loan l
     left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
     left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
     left join asset_category c on c.tenant_id = s.tenant_id and c.id = s.asset_category_id
     left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
     left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id
     left join charge ch on ch.tenant_id = l.tenant_id and ch.id = l.deposit_charge_id";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct LoanQuery {
    /// Solo quelle ancora fuori.
    #[serde(default)]
    pub open: bool,
    /// Solo quelle con un avviso.
    #[serde(default)]
    pub alerts: bool,
    pub person_id: Option<Uuid>,
}

/// Le consegne, con gli avvisi. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans", tag = "inventory", params(LoanQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn list(
    current: CurrentAccount,
    Query(q): Query<LoanQuery>,
) -> Result<Json<Vec<Loan>>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    // SQL: gli avvisi di ogni consegna (array dai `case`, sottoquery su iscrizioni e tessere)
    let rows = crate::sql::query_built(&format!(
        "select * from ({LOANS}) x
         where (not $3 or x.returned_on is null) and (not $4 or jsonb_array_length(x.alerts) > 0)
           and ($5::uuid is null or x.person_id = $5)
         order by x.returned_on is not null, x.starts_on desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .bind(q.open)
    .bind(q.alerts)
    .bind(q.person_id)
    .all()
    .await?;
    Ok(Json(rows))
}

/// I beni in consegna a chi accede e ai figli. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-loans", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn portal(current: CurrentAccount) -> Result<Json<Vec<Loan>>, AppError> {
    let family: Vec<Uuid> = crate::portal::family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    // SQL: la stessa lettura dell'elenco (`LOANS`)
    let rows = crate::sql::query_built(&format!(
        "select * from ({LOANS}) x where x.person_id = any($3) and x.returned_on is null order by x.starts_on"
    ))
    .bind(&current.tenant.default_locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .bind(&family).all()
    .await?;
    Ok(Json(rows))
}

/// Il verbale di consegna in PDF, dal modello `verbale-consegna`; per un minore firma il tutore
/// che lo ha in tutela. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans/{asset_loan}/pdf", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn pdf(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    // SQL: la stessa lettura dell'elenco (`LOANS`)
    let loan: Loan = crate::sql::query_built(&format!("{LOANS} where l.id = $3"))
        .bind(&current.tenant.default_locale)
        .bind(Enrollment::ATTENDING.to_vec())
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    // SQL: l'etichetta della condizione da una sottoquery sull'elenco, la sezione dal bene o dall'articolo
    let (entity, serial, condition): (Uuid, Option<String>, Option<String>) = crate::sql::query(
        "select u.legal_entity_id, a.serial_number,
                (select coalesce(i.label_i18n ->> $2, i.label_i18n ->> 'it') from option_item i
                 join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                 where ol.code = 'asset_conditions' and i.code = l.condition_out)
         from asset_loan l
         left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
         left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
         join section u on u.tenant_id = l.tenant_id and u.id = coalesce(a.section_id, s.section_id)
         where l.id = $1",
    )
    .bind(id)
    .bind(&current.tenant.default_locale)
    .one()
    .await?;
    crate::actions::document_templates::ensure_defaults().await?;
    let mut data = crate::actions::document_templates::context_for(
        &current.tenant,
        "loan",
        loan.person_id,
        Some(entity),
        &id.simple().to_string()[..12],
    )
    .await?;
    if loan.person_id.is_none() {
        data["person"] = json!({"full_name": loan.holder_name});
    }
    // un minore: firma il tutore che ne ha la tutela
    let guardian: Option<String> = db::table("person as w")
        .join(
            "guardianship as gs",
            col("gs.ward_id").eq(col("w.id")) & col("gs.valid_to").is_null(),
        )
        .join("person as g", col("g.id").eq(col("gs.guardian_id")))
        .select([db::raw!("g.first_name || ' ' || g.last_name").alias("name")])
        .filter(col("w.id").eq(loan.person_id))
        .filter(db::raw!(
            "w.birth_date > current_date - interval '18 years'"
        ))
        .order_by(col("gs.can_sign").desc())
        .first()
        .await?;
    if let Some(g) = guardian {
        data["guardian"] = json!({ "full_name": g });
    }
    data["loan"] = json!({
        "starts_on": loan.starts_on.to_string(), "kind": loan.kind_label.to_lowercase(), "asset": loan.item,
        "code": loan.code, "serial": serial, "quantity": loan.quantity, "accessories": loan.accessories,
        "condition": condition, "due_on": loan.due_on.map(|d| d.to_string()), "deposit": loan.deposit_cents,
    });
    let (page, paper) = crate::layouts::render_latest("verbale-consegna", &data).await?;
    let bytes = crate::pdf::render(state.pdf_service.as_deref(), page, paper, false).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"verbale-consegna-{}.pdf\"",
                    loan.code.unwrap_or_else(|| "articolo".into())
                ),
            ),
        ],
        bytes,
    )
        .into_response())
}
