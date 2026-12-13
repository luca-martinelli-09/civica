//! Consegne dei beni (analisi M16): un bene singolo o pezzi di un articolo a quantità a una
//! persona o a un'organizzazione, col tipo dall'elenco `loan_kinds`, le date, la condizione e gli
//! accessori; la cauzione è un addebito con natura "deposito cauzionale" (non un'entrata); il
//! verbale si compone dal modello `verbale-consegna`. Gli avvisi elencano le consegne scadute e
//! quelle di chi ha lasciato il corso o non è più socio. Permesso `loan.manage`.

use crate::http::Query;
use crate::http::Valid;
use axum::response::{IntoResponse, Response};
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::asset_loans::Loan;
use crate::actions::inventory::{in_list, invalid};
use crate::actions::loans::{LoanInput, insert, set_status};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, AssetLoan, InventoryPolicy};
use crate::support::time::from_naive;

/// Consegna un bene. Un bene singolo è consegnato a una persona alla volta e solo se è
/// disponibile; un articolo a quantità solo entro i pezzi disponibili. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans", tag = "inventory", request_body = LoanInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`asset.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`asset.on_loan`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(l): Valid<LoanInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let id = insert(&l, current.id, &current.tenant.default_locale).await?;
    Ok(Created(Saved { id }))
}
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoanReturnInput {
    #[schema(value_type = Option<NaiveDate>)]
    pub returned_on: Option<laravel::time::civil::Date>,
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
    Params(id): Params<Uuid>,
    Valid(r): Valid<LoanReturnInput>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    if let Some(c) = &r.condition_in
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco").into());
    }
    let loan = AssetLoan::find(id).await?.ok_or(AppError::NotFound)?;
    let accessories = loan.accessory_list();
    if let Some(odd) = r
        .missing_accessories
        .iter()
        .find(|a| !accessories.contains(a))
    {
        return Err(invalid(format!("{odd} non è fra gli accessori della consegna")).into());
    }
    // restituita una volta sola: la condizione sta nella stessa istruzione che scrive
    let returned = r.returned_on;
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let done = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::returned_on.is_null())
        .filter(db::raw!(
            "coalesce({returned}, (now() at time zone 'Europe/Rome')::date) >= starts_on"
        ))
        .update_values(values! {
            returned_on: db::raw!("coalesce({returned}, (now() at time zone 'Europe/Rome')::date)"),
            condition_in: &r.condition_in,
            note: db::raw!("coalesce(note || E'\\n', '') || coalesce({note}, '')"),
            accessories_missing: json!(r.missing_accessories),
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    if let Some(asset) = loan.asset_id {
        set_status(asset, "available").await?;
        if let Some(c) = &r.condition_in {
            update!(models::Asset::query().filter(models::Asset::id.eq(asset)) { condition: c })
                .await?;
        }
    }
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    Params(id): Params<Uuid>,
    Valid(a): Valid<AccessoriesBack>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let mut loan = AssetLoan::query()
        .filter(AssetLoan::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let missing = loan.missing_list();
    if a.accessories.is_empty() || a.accessories.iter().any(|x| !missing.contains(x)) {
        return Err(invalid("accessori non mancanti in questa consegna").into());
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
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoanHandover {
    /// Chi lo riceve adesso.
    pub person_id: Uuid,
    /// Tipo della nuova consegna; predefinito quello di prima.
    pub kind: Option<String>,
    pub enrollment_id: Option<Uuid>,
    #[schema(value_type = Option<NaiveDate>)]
    pub due_on: Option<laravel::time::civil::Date>,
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
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn handover(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(h): Valid<LoanHandover>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let mut loan = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::returned_on.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if loan.person_id == Some(h.person_id) {
        return Err(invalid("è già suo").into());
    }
    let to = models::Person::find(h.person_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(c) = &h.condition
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco").into());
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
            starts_on: Some(from_naive(today)),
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
    Ok(Created(Saved { id: new }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn charge_damage(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<LoanDamage>,
) -> laravel::Result<Created<Saved>> {
    let what = d.description.trim();
    if what.is_empty() || what.chars().count() > 200 || d.amount_cents <= 0 {
        return Err(invalid("descrizione e importo dei danni").into());
    }
    current.authorize(InventoryPolicy::lend, ()).await?;
    let (person, section, item) = crate::actions::data::asset_loans::damage_target(id).await?;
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
    Ok(Created(Saved { id: charge }))
}

/// Segna che la copia firmata del verbale è tornata in segreteria. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/signed", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn mark_signed(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let done = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::signed_received_on.is_null())
        .update_values(
            values! { signed_received_on: db::raw!("(now() at time zone 'Europe/Rome')::date") },
        )
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LoanQuery {
    /// Solo quelle ancora fuori.
    #[serde(default)]
    pub open: bool,
    /// Solo quelle con un avviso.
    #[serde(default)]
    pub alerts: bool,
    #[param(nullable)]
    pub person_id: Option<Uuid>,
}

/// Le consegne, con gli avvisi. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans", tag = "inventory", params(LoanQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<LoanQuery>,
) -> laravel::Result<Json<Vec<Loan>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = crate::actions::data::asset_loans::list(
        &current.tenant.default_locale,
        q.open,
        q.alerts,
        q.person_id,
    )
    .await?;
    Ok(Json(rows))
}
/// Il verbale di consegna in PDF, dal modello `verbale-consegna`; per un minore firma il tutore
/// che lo ha in tutela. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans/{asset_loan}/pdf", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn pdf(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let loan = crate::actions::data::asset_loans::find(&current.tenant.default_locale, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, serial, condition) =
        crate::actions::data::asset_loans::pdf_details(id, &current.tenant.default_locale).await?;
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
    let guardian = crate::actions::data::asset_loans::signing_guardian(loan.person_id).await?;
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
