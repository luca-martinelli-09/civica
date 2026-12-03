//! Abbinamento di un'entrata dell'estratto conto alle rate aperte.

use crate::http::Valid;
use crate::sql::Fetch as _;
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
    current.authorize(PaymentPolicy::record, ()).await?;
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
    // SQL: lucchetto sulle rate (`for update of i`) col residuo dagli incassi validi
    let open: Vec<(Uuid, i64)> = crate::sql::query(
        "select i.id,
                i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                           join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                           where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where i.id = any($1) and c.legal_entity_id = $2 and i.cancelled_at is null
         order by i.due_date for update of i",
    )
    .bind(&m.installment_ids)
    .bind(entity).all()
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
