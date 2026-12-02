use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Riga dell'estratto conto importata su un conto bancario; diventa al più un movimento: un
/// incasso, una spesa, un movimento a mano o un giroconto.
#[model(table = "bank_transaction")]
pub struct BankTransaction {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub booked_on: Date,
    pub amount_cents: i64,
    #[default]
    pub description: String,
    pub counterparty: Option<String>,
    pub fingerprint: String,
    pub payment_id: Option<Uuid>,
    pub matched_at: Option<Timestamp>,
    #[default]
    pub imported_at: Timestamp,
    pub cash_account_id: Uuid,
    pub expense_id: Option<Uuid>,
    pub cash_entry_id: Option<Uuid>,
    pub cash_transfer_id: Option<Uuid>,
}

impl BankTransaction {
    /// Già diventata un movimento.
    pub fn assigned(&self) -> bool {
        self.payment_id.is_some()
            || self.expense_id.is_some()
            || self.cash_entry_id.is_some()
            || self.cash_transfer_id.is_some()
    }
}
