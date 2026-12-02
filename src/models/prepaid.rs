use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Conto di credito di una persona verso un'entità: il saldo è la somma dei movimenti.
#[model(table = "prepaid_account")]
pub struct PrepaidAccount {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub legal_entity_id: Uuid,
    /// `person`, `family`.
    #[default]
    pub scope: String,
}

/// Movimento del credito: solo inserimenti.
#[model(table = "prepaid_entry")]
pub struct PrepaidEntry {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub prepaid_account_id: Uuid,
    pub amount_cents: i64,
    /// `prepaid`, `refund`, `transfer`, `modification`, `manual`, `import`, `use`, `expiry`.
    pub origin: String,
    pub payment_id: Option<Uuid>,
    pub refund_id: Option<Uuid>,
    pub note: Option<String>,
    #[default]
    pub at: Timestamp,
    #[default]
    pub created_by_account_id: Option<Uuid>,
    pub expires_on: Option<Date>,
}
