use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

/// Fattura in bozza: senza numero né data, si modifica e si elimina finché non si emette.
#[model(table = "invoice_draft")]
pub struct InvoiceDraft {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub person_id: Option<Uuid>,
    pub lines: Value,
    pub tax_regime: Option<String>,
    pub total_cents: i64,
    pub created_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
    #[default]
    pub updated_at: Timestamp,
}
