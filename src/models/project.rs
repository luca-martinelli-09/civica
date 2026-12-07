use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::{PROJECT_MANAGE, PROJECT_READ};

/// Progetto: raggruppa le cose da fare e ha i suoi stati.
#[model(table = "project")]
pub struct Project {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub archived_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
}

pub struct ProjectPolicy;

#[policy]
impl ProjectPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PROJECT_READ).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PROJECT_MANAGE).await
    }
}
