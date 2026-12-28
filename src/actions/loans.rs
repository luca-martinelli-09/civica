//! Le consegne dei beni: la registrazione con i controlli di disponibilità (dalla segreteria, dal
//! passaggio diretto e dall'import) e lo stato del bene che segue la consegna.

use chrono::Datelike;
use serde_json::json;
use uuid::Uuid;

use laravel::db::{self, col};
use laravel::model::{create, update};

use crate::actions::inventory::{ensure_lists, in_list, invalid, items_of};
use crate::error::AppError;
use crate::models::{self, AssetLoan};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    #[schema(value_type = Option<NaiveDate>)]
    pub starts_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub due_on: Option<laravel::time::civil::Date>,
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
    let starts = match l.starts_on {
        Some(d) => to_naive(d),
        None => crate::tenancy::today().await?,
    };
    if l.due_on.is_some_and(|d| to_naive(d) < starts) {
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
        // anche a chi è fuori dalla portata di chi consegna: i pezzi sono gli stessi
        let lent: i64 = crate::tenancy::unlimited(async || {
            Ok(AssetLoan::query()
                .filter(AssetLoan::asset_stock_id.eq(stock.id) & AssetLoan::returned_on.is_null())
                .sum(AssetLoan::quantity)
                .await?
                .unwrap_or(0))
        })
        .await?;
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
        due_on: l.due_on,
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

/// La pagina del verbale di consegna, dal modello `verbale-consegna`, e il codice del bene per il
/// nome del file.
pub(crate) async fn handover_page(
    tenant: &crate::tenancy::Tenant,
    id: Uuid,
) -> Result<(crate::pdf::Page, String), AppError> {
    let loan = crate::actions::data::asset_loans::find(&tenant.default_locale, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, serial, condition) =
        crate::actions::data::asset_loans::pdf_details(id, &tenant.default_locale).await?;
    let mut data = crate::actions::document_templates::context_for(
        tenant,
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
    let guardian = crate::actions::data::asset_loans::signing_guardian(loan.person_id).await?;
    if let Some(g) = guardian {
        data["guardian"] = json!({ "full_name": g });
    }
    data["loan"] = json!({
        "starts_on": loan.starts_on.to_string(), "kind": loan.kind_label.to_lowercase(), "asset": loan.item,
        "code": loan.code, "serial": serial, "quantity": loan.quantity, "accessories": loan.accessories,
        "condition": condition, "due_on": loan.due_on.map(|d| d.to_string()), "deposit": loan.deposit_cents,
    });
    let (html, paper) = crate::layouts::render_latest("verbale-consegna", &data).await?;
    Ok((
        crate::pdf::Page {
            html,
            paper,
            pdfa: false,
        },
        loan.code.unwrap_or_else(|| "articolo".into()),
    ))
}
