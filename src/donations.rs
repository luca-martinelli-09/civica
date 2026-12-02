//! Erogazioni liberali (analisi M7): una persona dona all'entità. Nasce un addebito con natura
//! "erogazione liberale", l'incasso e la ricevuta per erogazione liberale, numerata a parte. La
//! dicitura di detraibilità segue l'entità: ETS iscritto al RUNTS (art. 83 CTS) o ASD del registro
//! sportivo (art. 15, c. 1, lett. i-ter TUIR); in contanti non c'è detrazione, perché la legge
//! vuole un pagamento tracciabile. La ricevuta entra nel riepilogo per il 730 di chi dona.
//! [S] diciture e regole da far rivedere a un commercialista.

use crate::State;
use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PAYMENT_RECORD;

/// Modello interno della ricevuta per erogazione liberale.
pub const DONATION_HTML: &str = r#"<style>
  body { font-family: "DejaVu Sans", sans-serif; font-size: 10pt; color: #1f1d1a; }
  .number { text-align: right; } h1 { font-size: 15pt; margin: 18pt 0 4pt; } .muted { color: #6b655c; }
  .deduction { margin-top: 10pt; font-size: 9pt; } footer { margin-top: 28pt; font-size: 8pt; }
</style>
<div class="muted number">Ricevuta n. {{ receipt.number }} del {{ receipt.date | date }}</div>
<h1>Ricevuta per erogazione liberale</h1>
<p>Si dichiara di aver ricevuto da <strong>{{ person.full_name }}</strong>{% if person.tax_code %}, codice fiscale {{ person.tax_code }}{% endif %}, la somma di <strong>{{ receipt.total | money }}</strong> a titolo di erogazione liberale, senza alcuna controprestazione, con pagamento in {{ receipt.method }}.</p>
{% for d in deductions %}<p class="deduction">{{ d.wording }}</p>{% endfor %}
{% if stamp_duty %}<p class="deduction">{{ stamp_duty.wording }}</p>{% endif %}
<footer class="muted">{% if verify_qr %}<div style="width:22mm">{{ verify_qr }}</div>{% endif %}Codice di verifica {{ document.verification_code }}{% if document.verify_url %} · {{ document.verify_url }}{% endif %}</footer>"#;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DonationInput {
    pub legal_entity_id: Uuid,
    pub donor_person_id: Uuid,
    pub amount_cents: i64,
    /// `cash`, `bank_transfer`, `pos` o `check`.
    pub method: String,
    /// Predefinita oggi.
    #[serde(default)]
    pub received_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Donation {
    pub payment_id: Uuid,
    pub receipt: crate::receipts::Receipt,
    /// La ricevuta porta la dicitura di detraibilità.
    pub deductible: bool,
}

/// Registra un'erogazione liberale con la sua ricevuta. Permesso `payment.record`.
#[utoipa::path(post, path = "/donations", tag = "money", request_body = DonationInput,
    security(("session" = [])),
    responses((status = 201, body = Donation), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn record(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Json(d): Json<DonationInput>,
) -> Result<(StatusCode, Json<Donation>), AppError> {
    if d.amount_cents <= 0
        || !["cash", "bank_transfer", "pos", "check"].contains(&d.method.as_str())
    {
        return Err(AppError::PaymentInvalid(
            "importo e metodo della donazione".into(),
        ));
    }
    let day = d.received_on.unwrap_or_else(crate::tenancy::today_offline);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let charge: Uuid = sqlx::query_scalar(
        "insert into charge (legal_entity_id, person_id, source, description, fiscal_year, list_amount_cents,
                             revenue_nature_code, created_by_account_id)
         values ($1, $2, 'manual', 'Erogazione liberale', $3, $4, 'donation', $5) returning id",
    )
    .bind(d.legal_entity_id)
    .bind(d.donor_person_id)
    .bind(day.year() as i16)
    .bind(d.amount_cents)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| AppError::NotFound)?;
    let installment: Uuid = sqlx::query_scalar(
        "insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, $2, $3) returning id",
    )
    .bind(charge)
    .bind(day)
    .bind(d.amount_cents)
    .fetch_one(&mut *tx)
    .await?;
    let payment: Uuid = sqlx::query_scalar(
        "insert into payment (legal_entity_id, payer_person_id, method, amount_cents, status, received_on,
                              recorded_by_account_id)
         values ($1, $2, $3, $4, 'succeeded', $5, $6) returning id",
    )
    .bind(d.legal_entity_id)
    .bind(d.donor_person_id)
    .bind(&d.method)
    .bind(d.amount_cents)
    .bind(day)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("insert into payment_allocation (payment_id, installment_id, amount_cents) values ($1, $2, $3)")
        .bind(payment)
        .bind(installment)
        .bind(d.amount_cents)
        .execute(&mut *tx)
        .await?;

    // la regola dell'entità: ETS prima di ASD; in contanti nessuna
    let rule: Option<(String, String)> = if d.method == "cash" {
        None
    } else {
        sqlx::query_as(
            "select r.code, r.wording from platform.tax_rule r
             where r.code in ('donation_ets', 'donation_asd')
               and r.valid_from <= $2 and (r.valid_to is null or r.valid_to >= $2)
               and exists (select 1 from legal_entity_registration g
                           where g.legal_entity_id = $1 and g.registry = any(r.requires_registration)
                             and (g.since is null or g.since <= $2) and (g.until is null or g.until >= $2))
             order by r.code = 'donation_ets' desc limit 1",
        )
        .bind(d.legal_entity_id)
        .bind(day)
        .fetch_optional(&mut *tx)
        .await?
    };
    let year = day.year() as i16;
    let number: i32 =
        sqlx::query_scalar("select next_document_number($1, 'donation_receipt', '', $2)")
            .bind(d.legal_entity_id)
            .bind(year)
            .fetch_one(&mut *tx)
            .await?;
    let shown = format!("{year}/{number:04}");
    let code = Uuid::new_v4().simple().to_string()[..12].to_uppercase();
    let mut data = crate::document_templates::context_for(
        &mut tx,
        &current.tenant,
        "receipt",
        Some(d.donor_person_id),
        Some(d.legal_entity_id),
        &code,
    )
    .await?;
    let items = json!([{"description": "Erogazione liberale", "amount": d.amount_cents, "revenue_nature": "donation"}]);
    data["receipt"] = json!({"number": shown, "date": day.to_string(), "method": crate::receipts::method_it(&d.method),
                             "items": items, "total": d.amount_cents});
    let donor = data["person"]["full_name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    data["deductions"] = json!(rule.as_ref().map_or(vec![], |(code, wording)| vec![json!({
        "rule": code, "wording": wording.replace("{beneficiary}", &donor), "amount": d.amount_cents
    })]));
    data["stamp_duty"] =
        crate::receipts::stamp_duty(&mut tx, d.legal_entity_id, d.amount_cents).await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    crate::receipts::add_verification(&mut data, &origin, &code)?;
    crate::layouts::on_letterhead(&mut tx, DONATION_HTML, &data, None).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into fiscal_document (legal_entity_id, kind, year, number, issued_on, payment_id, issuer, recipient,
                                      lines, total_cents, data, verification_code)
         values ($1, 'donation_receipt', $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) returning id",
    )
    .bind(d.legal_entity_id)
    .bind(year)
    .bind(number)
    .bind(day)
    .bind(payment)
    .bind(&data["org"])
    .bind(&data["person"])
    .bind(&items)
    .bind(d.amount_cents)
    .bind(&data)
    .bind(&code)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(Donation {
            payment_id: payment,
            receipt: crate::receipts::Receipt { id, number: shown },
            deductible: rule.is_some(),
        }),
    ))
}
