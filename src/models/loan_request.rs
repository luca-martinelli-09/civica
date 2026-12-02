use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Richiesta di un bene dal portale, per sé o per un figlio.
#[model(table = "loan_request")]
pub struct LoanRequest {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub asset_category_id: Uuid,
    pub note: Option<String>,
    /// `open`, `fulfilled`, `rejected`.
    #[default]
    pub status: String,
    pub decision_note: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub requested_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}
