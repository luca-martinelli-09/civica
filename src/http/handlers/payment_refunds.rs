//! Rimborsi di un incasso: denaro restituito o credito a chi ha pagato.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::model::create;

use crate::AppState;
use crate::actions::credit::{account, receipt_left};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::from_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RefundInput {
    pub amount_cents: i64,
    /// `cash`, `bank_transfer` o `credit` (credito a chi ha pagato).
    pub method: String,
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RefundSaved {
    pub id: Uuid,
    /// Nota di credito collegata alla ricevuta per il denaro restituito (non per il credito).
    pub credit_note: Option<crate::actions::fiscal::CreditNote>,
}

/// Rimborsa la parte libera di un incasso (non ripartita su rate), o la mette a credito di chi ha
/// pagato. Il denaro restituito storna la ricevuta per lo stesso importo, con una nota di credito
/// collegata; il credito no, perché resta all'ente e paga altre rate. Permesso `refund.approve`.
#[utoipa::path(post, path = "/payments/{payment}/refund", tag = "money", params(("payment" = Uuid, Path)),
    request_body = RefundInput, security(("session" = [])),
    responses((status = 201, body = RefundSaved), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(payment): Params<Uuid>,
    Valid(r): Valid<RefundInput>,
) -> laravel::Result<Created<RefundSaved>> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    if !["cash", "bank_transfer", "credit"].contains(&r.method.as_str())
        || r.reason.trim().is_empty()
    {
        return Err(invalid("metodo e motivo del rimborso").into());
    }
    current.authorize(PaymentPolicy::refund, ()).await?;
    // SQL: lucchetto sull'incasso insieme alla parte libera, in una sola lettura
    let (entity, payer, method, available): (Uuid, Option<Uuid>, String, i64) = crate::sql::query(
        "select p.legal_entity_id, p.payer_person_id, p.method,
                (p.amount_cents - coalesce((select sum(amount_cents) from payment_allocation where payment_id = p.id), 0)
                                - coalesce((select sum(amount_cents) from refund where payment_id = p.id), 0))::bigint
         from payment p where p.id = $1 and p.status = 'succeeded' for update",
    )
    .bind(payment).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    if r.amount_cents <= 0 || r.amount_cents > available {
        return Err(invalid("importo oltre la parte libera dell'incasso").into());
    }
    if method == "credit" && r.method != "credit" {
        return Err(invalid("un pagamento col credito torna solo a credito").into());
    }
    let id = create!(models::Refund {
        payment_id: payment,
        amount_cents: r.amount_cents,
        refunded_on: from_naive(crate::tenancy::today().await?),
        reason: r.reason.trim(),
        created_by_account_id: current.id,
        method: &r.method,
        approved_by_account_id: current.id,
    })
    .await?
    .id;
    if r.method == "credit" {
        let payer =
            payer.ok_or_else(|| invalid("incasso senza pagante: il credito va a una persona"))?;
        let (account, _) = account(payer, entity).await?;
        create!(models::PrepaidEntry {
            prepaid_account_id: account,
            amount_cents: r.amount_cents,
            origin: "refund",
            refund_id: id,
            note: r.reason.trim(),
        })
        .await?;
    }
    let credit_note = match receipt_left(payment).await? {
        Some((receipt, left)) if r.method != "credit" && left > 0 => {
            let origin = crate::tenancy::origin(&headers, state.secure_cookies);
            Some(
                crate::actions::fiscal::issue_credit_note(
                    &origin,
                    receipt,
                    Some(r.amount_cents.min(left)),
                    &format!("Rimborso: {}", r.reason.trim()),
                )
                .await?,
            )
        }
        _ => None,
    };
    Ok(Created(RefundSaved { id, credit_note }))
}
