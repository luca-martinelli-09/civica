use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

/// Preventivo a un'organizzazione o a una persona, numerato per entità e anno; diventa al più una fattura.
#[model(table = "estimate")]
pub struct Estimate {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub person_id: Option<Uuid>,
    pub year: i16,
    pub number: i32,
    pub issued_on: Date,
    pub valid_until: Option<Date>,
    pub lines: Value,
    pub notes: Option<String>,
    pub total_cents: i64,
    /// `open`, `accepted`, `rejected`, `invoiced`.
    #[default]
    pub status: String,
    pub invoice_id: Option<Uuid>,
    pub created_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}
