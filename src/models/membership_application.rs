use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Domanda di ammissione a socio, decisa dal consiglio o al pagamento della quota.
#[model(table = "membership_application")]
pub struct MembershipApplication {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// Chi chiede: una persona o un ente (`organization_id`) col suo rappresentante.
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub representative_person_id: Option<Uuid>,
    #[default]
    pub submitted_at: Timestamp,
    pub submitted_by_account_id: Option<Uuid>,
    /// `pending`, `approved`, `rejected`, `withdrawn`.
    #[default]
    pub status: String,
    pub decided_on: Option<Date>,
    pub decision_ref: Option<String>,
    pub rejection_reason: Option<String>,
    pub membership_type_id: Option<Uuid>,
    pub category: Option<String>,
    /// `desk` (allo sportello), `paper` (modulo cartaceo), `online` (dall'area personale).
    #[default]
    pub channel: String,
    /// I campi del socio compilati con la domanda: passano al socio quando è approvata.
    #[default]
    pub custom: serde_json::Value,
}

impl MembershipApplication {
    pub fn is_pending() -> laravel::db::Condition {
        MembershipApplication::status.eq("pending")
    }
}
