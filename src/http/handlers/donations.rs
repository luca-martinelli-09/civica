//! Erogazioni liberali (analisi M7): una persona dona all'entità. Nasce un addebito con natura
//! "erogazione liberale", l'incasso e la ricevuta per erogazione liberale, numerata a parte. La
//! dicitura di detraibilità segue l'entità: ETS iscritto al RUNTS (art. 83 CTS) o ASD del registro
//! sportivo (art. 15, c. 1, lett. i-ter TUIR); in contanti non c'è detrazione, perché la legge
//! vuole un pagamento tracciabile. La ricevuta entra nel riepilogo per il 730 di chi dona.
//! [S] diciture e regole da far rivedere a un commercialista.

use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::Datelike;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use laravel::model::create;

use crate::AppState;
use crate::actions::receipts::DONATION_HTML;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DonationInput {
    pub legal_entity_id: Uuid,
    pub donor_person_id: Uuid,
    pub amount_cents: i64,
    /// `cash`, `bank_transfer`, `pos`, `check` o `paypal`.
    pub method: String,
    /// Predefinita oggi.
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub received_on: Option<laravel::time::civil::Date>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Donation {
    pub payment_id: Uuid,
    pub receipt: crate::actions::receipts::Receipt,
    /// La ricevuta porta la dicitura di detraibilità.
    pub deductible: bool,
}

/// Registra un'erogazione liberale con la sua ricevuta. Permesso `payment.record`.
#[utoipa::path(post, path = "/donations", tag = "money", request_body = DonationInput,
    security(("session" = [])),
    responses((status = 201, body = Donation), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(d): Valid<DonationInput>,
) -> laravel::Result<Created<Donation>> {
    if d.amount_cents <= 0
        || !["cash", "bank_transfer", "pos", "check", "paypal"].contains(&d.method.as_str())
    {
        return Err(AppError::PaymentInvalid("importo e metodo della donazione".into()).into());
    }
    let day = d
        .received_on
        .map(to_naive)
        .unwrap_or_else(crate::tenancy::today_offline);
    current.authorize(PaymentPolicy::record, ()).await?;
    // la ricevuta prende questa data e il numero del suo anno
    if day > crate::tenancy::today().await? {
        return Err(AppError::PaymentInvalid("data della donazione nel futuro".into()).into());
    }
    crate::actions::checks::enforce(d.donor_person_id, "payment").await?;
    let charge = create!(models::Charge {
        legal_entity_id: d.legal_entity_id,
        person_id: d.donor_person_id,
        source: "manual",
        description: "Erogazione liberale",
        fiscal_year: day.year() as i16,
        list_amount_cents: d.amount_cents,
        revenue_nature_code: "donation",
        created_by_account_id: current.id,
    })
    .await
    .map_err(|_| AppError::NotFound)?
    .id;
    let installment = create!(models::Installment {
        charge_id: charge,
        seq: 1_i16,
        due_date: from_naive(day),
        amount_cents: d.amount_cents,
    })
    .await?
    .id;
    let payment = create!(models::Payment {
        legal_entity_id: d.legal_entity_id,
        payer_person_id: d.donor_person_id,
        method: &d.method,
        amount_cents: d.amount_cents,
        status: "succeeded",
        received_on: from_naive(day),
        recorded_by_account_id: current.id,
    })
    .await?
    .id;
    crate::actions::payments::allocate_to(payment, &[(installment, d.amount_cents)]).await?;

    // la regola dell'entità: ETS prima di ASD; in contanti nessuna
    let rule: Option<(String, String)> = if d.method == "cash" {
        None
    } else {
        crate::actions::data::donations::deduction_rule(d.legal_entity_id, day).await?
    };
    let year = day.year() as i16;
    let number = crate::actions::data::donations::next_number(d.legal_entity_id, year).await?;
    let shown = crate::actions::fiscal::label("", year, number);
    let code = Uuid::new_v4().simple().to_string()[..12].to_uppercase();
    let mut data = crate::actions::document_templates::context_for(
        &current.tenant,
        "receipt",
        Some(d.donor_person_id),
        Some(d.legal_entity_id),
        &code,
    )
    .await?;
    let items = json!([{"description": "Erogazione liberale", "amount": d.amount_cents, "revenue_nature": "donation"}]);
    data["receipt"] = json!({"number": shown, "date": day.to_string(), "method": crate::actions::receipts::method_it(&d.method),
                             "items": items, "total": d.amount_cents});
    let donor = data["person"]["full_name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    data["deductions"] = json!(rule.as_ref().map_or(vec![], |(code, wording)| vec![json!({
        "rule": code, "wording": wording.replace("{beneficiary}", &donor), "amount": d.amount_cents
    })]));
    data["stamp_duty"] =
        crate::actions::receipts::stamp_duty(d.legal_entity_id, d.amount_cents).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    crate::actions::receipts::add_verification(&mut data, &origin, &code)?;
    crate::layouts::on_letterhead(DONATION_HTML, &data, None).await?;
    let id = create!(models::FiscalDocument {
        legal_entity_id: d.legal_entity_id,
        kind: "donation_receipt",
        year,
        number,
        issued_on: from_naive(day),
        payment_id: payment,
        issuer: &data["org"],
        recipient: &data["person"],
        lines: &items,
        total_cents: d.amount_cents,
        data: &data,
        verification_code: &code,
    })
    .await?
    .id;
    Ok(Created(Donation {
        payment_id: payment,
        receipt: crate::actions::receipts::Receipt { id, number: shown },
        deductible: rule.is_some(),
    }))
}
