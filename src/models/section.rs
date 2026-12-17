use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::{OFFER_READ, PERSON_READ, STRUCTURE_MANAGE};

/// Unità organizzativa dell'ente (sezione, scuola, gruppo), di un'entità giuridica.
#[model(table = "section")]
pub struct Section {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub code: String,
    pub name_i18n: serde_json::Value,
    #[default]
    pub active: bool,
    pub unit_type_id: Option<Uuid>,
}

pub struct SectionPolicy;

#[policy]
impl SectionPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits_any(&[PERSON_READ, OFFER_READ]).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
