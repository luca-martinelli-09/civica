use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::numeric::Decimal;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::Person;
use crate::permissions::{PAYOUT_MANAGE, PERSON_READ, STAFF_MANAGE, has};

/// Incarico dello staff: inquadramento, ruolo (elenco `staff_roles`), periodo e compenso.
#[model(table = "engagement")]
pub struct Engagement {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub section_id: Uuid,
    /// `volunteer`, `sport_work`, `occasional`, `employee`, `vat`.
    pub classification: String,
    pub role: String,
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    /// `{"kind": "hourly|per_lesson|flat", "amount_cents": 2500}`.
    pub rate: Option<Value>,
    pub letter_document_id: Option<Uuid>,
    pub letter_acknowledged_at: Option<Timestamp>,
    pub rasd_notified_on: Option<Date>,
    pub note: Option<String>,
    #[default]
    pub created_at: Timestamp,
}

/// Compenso di un periodo di un incarico, poi pagato in una distinta.
#[model(table = "compensation")]
pub struct Compensation {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub engagement_id: Uuid,
    pub period_start: Date,
    pub period_end: Date,
    /// Ore o lezioni dal registro.
    pub units: Option<Decimal>,
    pub amount_cents: i64,
    pub payout_batch_id: Option<Uuid>,
    pub paid_to_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
}

/// IBAN di un collaboratore (cifrato): vale per i bonifici dopo la verifica del tesoriere.
#[model(table = "payee_bank_account")]
pub struct PayeeBankAccount {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    #[serde(skip)]
    pub iban_enc: Vec<u8>,
    pub iban_last4: String,
    pub holder_name: String,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    pub entered_by_account_id: Option<Uuid>,
    pub verified_by_account_id: Option<Uuid>,
    pub verified_at: Option<Timestamp>,
}

/// Distinta dei bonifici di compensi e rimborsi.
#[model(table = "payout_batch")]
pub struct PayoutBatch {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub execution_date: Date,
    /// `draft`, `exported`, `paid`.
    #[default]
    pub status: String,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
}

/// Rimborso spese chiesto da un collaboratore, approvato dal tesoriere e pagato in distinta.
#[model(table = "expense_claim")]
pub struct ExpenseClaim {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    /// `documented` o `self_certified`.
    pub kind: String,
    pub description: String,
    pub amount_cents: i64,
    pub incurred_on: Date,
    /// `submitted`, `approved`, `rejected`.
    #[default]
    pub status: String,
    pub decided_by_account_id: Option<Uuid>,
    pub decided_at: Option<Timestamp>,
    pub rejection_reason: Option<String>,
    pub payout_batch_id: Option<Uuid>,
    pub paid_to_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,

    #[belongs_to]
    pub person: BelongsTo<Person>,
}

/// Staff: incarichi, compensi, polizze, rimborsi e distinte.
pub struct StaffPolicy;

#[policy]
impl StaffPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STAFF_MANAGE).await
    }

    /// Tariffe e compensi: chi gestisce lo staff o lo paga.
    pub async fn view_pay(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits_any(&[STAFF_MANAGE, PAYOUT_MANAGE]).await
    }

    /// Distinte, verifica degli IBAN, decisione sui rimborsi.
    pub async fn pay(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PAYOUT_MANAGE).await
    }

    /// I dati di una persona (IBAN, rimborsi, dichiarazioni): lo staff o la persona stessa.
    pub async fn edit_person(account: &CurrentAccount, person: &Uuid) -> laravel::Result<Access> {
        Ok(
            if *person == account.person_id || has(account.id, STAFF_MANAGE).await? {
                Access::allow()
            } else {
                Access::deny(AppError::Forbidden(STAFF_MANAGE).code())
            },
        )
    }
}
