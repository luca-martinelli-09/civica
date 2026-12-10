use laravel::auth::{Access, policy};
use laravel::model::{HasMany, model};
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::models::{MembershipPeriod, MembershipStatusChange};
use crate::permissions::{MEMBERSHIP_ADMIT, MEMBERSHIP_STATUS_SET, PERSON_READ, STRUCTURE_MANAGE};

/// Un socio nel libro soci di un'entità: il numero resta unico nell'entità, anche dopo la cessazione.
#[model(table = "membership")]
pub struct Membership {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// Il socio: una persona o un ente (`organization_id`), mai entrambi.
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Chi vota e firma per l'ente socio.
    pub representative_person_id: Option<Uuid>,
    pub member_number: i32,
    pub category: String,
    pub admitted_on: Option<Date>,
    pub admission_ref: Option<String>,
    pub application_id: Option<Uuid>,
    pub ended_on: Option<Date>,
    pub end_reason: Option<String>,
    pub end_ref: Option<String>,
    pub admitted_year: Option<i16>,
    pub member_since_year: Option<i16>,
    pub membership_type_id: Option<Uuid>,
    pub status_code: Option<String>,
    #[default]
    pub status_is_manual: bool,
    #[default]
    pub custom: serde_json::Value,
    pub ratified_on: Option<Date>,
    pub card_code: Option<String>,

    #[has_many]
    pub periods: HasMany<MembershipPeriod>,
    #[has_many]
    pub status_changes: HasMany<MembershipStatusChange>,
}

impl Membership {
    /// Il rapporto è in corso (non cessato).
    pub fn is_active() -> laravel::db::Condition {
        Membership::ended_on.is_null()
    }
}

pub struct MembershipPolicy;

#[policy]
impl MembershipPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn admit(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(MEMBERSHIP_ADMIT).await
    }

    pub async fn set_status(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(MEMBERSHIP_STATUS_SET).await
    }

    /// Tipi di tessera, regole di stato e numeri socio.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
