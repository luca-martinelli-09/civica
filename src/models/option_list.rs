use laravel::auth::{Access, policy};
use laravel::model::{HasMany, model};
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::models::OptionItem;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Elenco di opzioni dei campi a scelta (es. "Taglie").
#[model(table = "option_list")]
pub struct OptionList {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name_i18n: serde_json::Value,

    #[has_many]
    pub items: HasMany<OptionItem>,
}

pub struct OptionListPolicy;

#[policy]
impl OptionListPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }

    pub async fn update(account: &CurrentAccount, _list: &OptionList) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
