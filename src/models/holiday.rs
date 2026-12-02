use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Festività o chiusura dell'ente: un periodo con un nome.
#[model(table = "holiday")]
pub struct Holiday {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub starts_on: Date,
    pub ends_on: Date,
    pub name: String,
}

pub struct HolidayPolicy;

#[policy]
impl HolidayPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
