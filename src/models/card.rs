use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

/// Tessera di affiliazione di una persona presso un ente di affiliazione.
#[model(table = "card")]
pub struct Card {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub affiliation_body_id: Uuid,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    pub card_number: Option<String>,
    pub card_type: Option<String>,
    pub valid_from: Date,
    pub valid_to: Date,
    pub insurance: Option<String>,
}

pub struct CardPolicy;

#[policy]
impl CardPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn write(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}
