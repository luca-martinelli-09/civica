use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{CREDIT_USE, PAYMENT_RECORD, PAYMENT_VOID, PERSON_READ, REFUND_APPROVE};

/// Incasso reale, ripartito sulle rate (`payment_allocation`, chiave composta: query builder).
#[model(table = "payment")]
pub struct Payment {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub payer_person_id: Option<Uuid>,
    pub method: String,
    pub amount_cents: i64,
    #[default]
    pub fee_cents: i64,
    /// `pending`, `succeeded`, `failed`, `cancelled`.
    #[default]
    pub status: String,
    pub received_on: Option<Date>,
    pub provider: Option<String>,
    pub provider_ref: Option<String>,
    pub recorded_by_account_id: Option<Uuid>,
    pub note: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub cash_closing_id: Option<Uuid>,
    pub void_reason: Option<String>,
    pub voided_at: Option<Timestamp>,
    pub voided_by_account_id: Option<Uuid>,
    pub payer_organization_id: Option<Uuid>,
    pub cash_account_id: Option<Uuid>,
}

/// Rimborso di un incasso.
#[model(table = "refund")]
pub struct Refund {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub payment_id: Uuid,
    pub amount_cents: i64,
    pub refunded_on: Date,
    pub provider_ref: Option<String>,
    pub reason: String,
    pub created_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
    /// `provider`, `bank_transfer`, `cash`, `credit`.
    #[default]
    pub method: String,
    pub approved_by_account_id: Option<Uuid>,
    pub cash_closing_id: Option<Uuid>,
}

/// Chiusura di cassa di un operatore.
#[model(table = "cash_closing")]
pub struct CashClosing {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub account_id: Uuid,
    pub expected_cents: i64,
    pub counted_cents: i64,
    pub payments: i32,
    pub note: Option<String>,
    #[default]
    pub closed_at: Timestamp,
}

pub struct PaymentPolicy;

#[policy]
impl PaymentPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    /// Incassi, addebiti a mano, cassa, banca.
    pub async fn record(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PAYMENT_RECORD).await
    }

    /// Addebiti e incassi delle organizzazioni, che nessuna portata divide: chi vede tutto l'ente.
    pub async fn view_whole(account: &CurrentAccount) -> laravel::Result<Access> {
        if !crate::permissions::everywhere(account.id, PERSON_READ).await? {
            return Ok(Access::deny(
                crate::error::AppError::Forbidden(PERSON_READ).code(),
            ));
        }
        Self::view_any(account).await
    }

    /// Banca e registri fiscali: sono di tutto l'ente, un ruolo limitato non ci arriva.
    pub async fn whole(account: &CurrentAccount) -> laravel::Result<Access> {
        if !crate::permissions::everywhere(account.id, PAYMENT_RECORD).await? {
            return Ok(Access::deny(
                crate::error::AppError::Forbidden(PAYMENT_RECORD).code(),
            ));
        }
        account.permits(PAYMENT_RECORD).await
    }

    pub async fn void(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PAYMENT_VOID).await
    }

    pub async fn refund(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(REFUND_APPROVE).await
    }

    /// Pagare col credito della persona.
    pub async fn use_credit(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(CREDIT_USE).await
    }
}
