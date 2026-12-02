use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Un cambio di stato di un socio, nello storico.
#[model(table = "membership_status_change")]
pub struct MembershipStatusChange {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub membership_id: Uuid,
    pub from_code: Option<String>,
    pub to_code: Option<String>,
    #[default]
    pub changed_at: Timestamp,
    /// Chi l'ha deciso (predefinito: l'account della richiesta); vuoto = calcolo automatico.
    #[default]
    pub by_account_id: Option<Uuid>,
    pub reason: String,
    /// Delibera, se c'è.
    #[column("ref")]
    pub decision_ref: Option<String>,
}
