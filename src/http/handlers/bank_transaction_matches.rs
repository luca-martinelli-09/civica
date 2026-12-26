//! Abbinamento di un'entrata dell'estratto conto alle rate aperte.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MatchInput {
    pub installment_ids: Vec<Uuid>,
    pub payer_person_id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Matched {
    pub payment_id: Uuid,
    pub receipt: Option<crate::actions::receipts::Receipt>,
}

/// Abbina un'entrata alle rate scelte: nasce l'incasso col bonifico, ripartito e con la ricevuta.
/// Permesso `payment.record`.
#[utoipa::path(post, path = "/bank/transactions/{transaction}/match", tag = "money", params(("transaction" = Uuid, Path)),
    request_body = MatchInput, security(("session" = [])),
    responses((status = 201, body = Matched), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(m): Valid<MatchInput>,
) -> laravel::Result<Created<Matched>> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    current.authorize(PaymentPolicy::whole, ()).await?;
    let row = models::BankTransaction::query()
        .filter(models::BankTransaction::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, account, booked_on, amount) = (
        row.legal_entity_id,
        row.cash_account_id,
        to_naive(row.booked_on),
        row.amount_cents,
    );
    if row.assigned() || amount <= 0 {
        return Err(invalid("movimento già abbinato o in uscita").into());
    }
    let open = crate::actions::data::bank_transaction_matches::open_installments(
        &m.installment_ids,
        entity,
    )
    .await?;
    if open.is_empty() || open.len() != m.installment_ids.len() {
        return Err(invalid("rate dell'entità").into());
    }
    let parts =
        crate::actions::payments::allocate(amount, &open).map_err(AppError::PaymentInvalid)?;
    let payment = create!(models::Payment {
        legal_entity_id: entity,
        payer_person_id: m.payer_person_id,
        method: "bank_transfer",
        amount_cents: amount,
        status: "succeeded",
        received_on: from_naive(booked_on),
        recorded_by_account_id: current.id,
        note: "Da estratto conto",
        cash_account_id: account,
    })
    .await?
    .id;
    crate::actions::payments::allocate_to(payment, &parts).await?;
    update!(models::BankTransaction::query().filter(models::BankTransaction::id.eq(id)) {
        payment_id: payment,
        matched_at: laravel::now().timestamp(),
    })
    .await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let receipt = crate::actions::receipts::issue(&current.tenant, payment, &origin).await?;
    crate::membership_fees::confirm_paid(payment).await?;
    Ok(Created(Matched {
        payment_id: payment,
        receipt: Some(receipt),
    }))
}

/// Scollega una riga dell'estratto conto dal suo movimento (incasso, spesa, movimento a mano o
/// giroconto), che resta com'è: la riga torna da abbinare. Permesso `payment.record`.
#[utoipa::path(delete, path = "/bank/transactions/{transaction}/match", tag = "money", params(("transaction" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`payment.invalid`: la riga non è abbinata"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<laravel::http::NoContent> {
    current.authorize(PaymentPolicy::whole, ()).await?;
    // spese, movimenti a mano e giroconti si abbinano con `ledger.manage`: anche si scollegano
    if crate::actions::data::bank_transaction_matches::on_ledger(id).await? {
        current
            .authorize(crate::models::LedgerPolicy::manage, ())
            .await?;
    }
    let was = crate::actions::data::bank_transaction_matches::unmatch(id).await?;
    match was {
        None => Err(AppError::NotFound.into()),
        Some(false) => Err(AppError::PaymentInvalid("la riga non è abbinata".into()).into()),
        Some(true) => Ok(laravel::http::NoContent),
    }
}
