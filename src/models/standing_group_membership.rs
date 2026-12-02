use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

/// Un periodo di una persona in un gruppo stabile, con la sua posizione; un passaggio lo chiude e
/// ne apre un altro.
#[model(table = "standing_group_membership")]
pub struct StandingGroupMembership {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub standing_group_id: Uuid,
    pub person_id: Uuid,
    pub position: Option<String>,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
}

pub struct StandingGroupMembershipPolicy;

#[policy]
impl StandingGroupMembershipPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    pub async fn update(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}
