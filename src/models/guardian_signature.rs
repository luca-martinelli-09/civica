use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::Person;

/// La firma di un tutore su un'iscrizione, un'informativa, un documento emesso o una domanda di
/// ammissione o una prenotazione di un minore.
#[model(table = "guardian_signature")]
pub struct GuardianSignature {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    /// Il minore.
    pub person_id: Uuid,
    pub guardian_id: Uuid,
    /// `enrollment`, `notice`, `issued_document`, `membership_application`, `booking`,
    /// `booking_participant`.
    pub subject_table: String,
    pub subject_id: Uuid,
    /// Con un solo tutore: dichiara che l'altro è d'accordo.
    #[default]
    pub declaration: bool,
    #[default]
    pub signed_at: Timestamp,
    #[default]
    pub signed_by_account_id: Option<Uuid>,
    #[default]
    pub channel: String,

    #[belongs_to]
    pub guardian: BelongsTo<Person>,
}
