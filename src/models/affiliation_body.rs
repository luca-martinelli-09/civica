use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Ente di affiliazione (FSN, EPS, reti nazionali come ANBIMA), con il codice unico nell'ente.
#[model(table = "affiliation_body")]
pub struct AffiliationBody {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// `fsn`, `dsa`, `eps`, `national_network`, `other`.
    pub kind: String,
}

pub struct AffiliationBodyPolicy;

#[policy]
impl AffiliationBodyPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
