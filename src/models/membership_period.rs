use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// Un periodo coperto dalla quota di un socio.
#[model(table = "membership_period")]
pub struct MembershipPeriod {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub membership_id: Uuid,
    pub membership_type_id: Uuid,
    pub starts_on: Date,
    pub ends_on: Date,
    /// `payment`, `manual`, `import`.
    #[default]
    pub source: String,
    #[default]
    pub created_at: Timestamp,
    pub charge_id: Option<Uuid>,
    /// L'iscrizione al corso che comprende la quota, quando non ha un suo addebito.
    pub enrollment_id: Option<Uuid>,
    /// Il motivo dell'esenzione dalla quota; assente = la quota si deve.
    pub exempt_reason: Option<String>,
    /// La delibera dell'esenzione.
    pub exempt_ref: Option<String>,
}
