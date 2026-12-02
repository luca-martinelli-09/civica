use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Gruppo stabile (organico della banda, coro, gruppo volontari), con le posizioni prese da un
/// elenco di opzioni.
#[model(table = "standing_group")]
pub struct StandingGroup {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub section_id: Uuid,
    pub name_i18n: serde_json::Value,
    pub position_list_id: Option<Uuid>,
    #[default]
    pub active: bool,
}

pub struct StandingGroupPolicy;

#[policy]
impl StandingGroupPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }

    pub async fn update(
        account: &CurrentAccount,
        _group: &StandingGroup,
    ) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
