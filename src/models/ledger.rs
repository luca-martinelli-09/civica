use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::LEDGER_MANAGE;

// `cash_account` ha `methods text[]`, che i modelli non hanno: resta senza modello.

/// Movimento inserito a mano su un conto (interessi, spese bancarie, entrate senza ricevuta).
#[model(table = "cash_entry")]
pub struct CashEntry {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub cash_account_id: Uuid,
    pub entry_date: Date,
    /// Positivo entrata, negativo uscita.
    pub amount_cents: i64,
    pub description: String,
    pub created_by_account_id: Option<Uuid>,
}

/// Giroconto fra due conti.
#[model(table = "cash_transfer")]
pub struct CashTransfer {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub from_cash_account_id: Uuid,
    pub to_cash_account_id: Uuid,
    pub amount_cents: i64,
    pub transferred_on: Date,
    pub note: Option<String>,
    pub created_by_account_id: Option<Uuid>,
}

/// Spesa pagata da un conto.
#[model(table = "expense")]
pub struct Expense {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub cash_account_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub supplier: Option<String>,
    pub description: String,
    pub amount_cents: i64,
    pub paid_on: Date,
    pub created_by_account_id: Option<Uuid>,
}

/// Giustificativo di una spesa: il file è sul disco (`files.rs`), qui il percorso.
#[model(table = "expense_attachment")]
pub struct ExpenseAttachment {
    #[default]
    pub tenant_id: Uuid,
    #[key]
    pub expense_id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub path: String,
}

/// Tag dei movimenti, con la voce del rendiconto proposta.
#[model(table = "tag")]
pub struct Tag {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub name: String,
    pub color: Option<String>,
    pub report_line: Option<String>,
    pub archived_at: Option<Timestamp>,
}

/// Centro di costo: sezione, evento, progetto, raccolta fondi.
#[model(table = "cost_center")]
pub struct CostCenter {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub kind: String,
    pub name: String,
    pub closed_on: Option<Date>,
}

pub struct LedgerPolicy;

#[policy]
impl LedgerPolicy {
    /// Conti, movimenti, spese, tag e centri di costo.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(LEDGER_MANAGE).await
    }
}
