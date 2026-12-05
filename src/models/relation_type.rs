use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RelationTarget {
    Person,
    Organization,
}

/// Tipo di relazione configurabile (delega al ritiro, referente…), verso una persona o
/// un'organizzazione.
#[model(table = "relation_type")]
pub struct RelationType {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name_i18n: serde_json::Value,
    pub target: RelationTarget,
    /// Chi sta dal lato di partenza: una persona o un'organizzazione.
    #[default]
    pub source: RelationTarget,
    #[default]
    pub requires_document: bool,
    #[default]
    pub active: bool,
}

pub struct RelationTypePolicy;

#[policy]
impl RelationTypePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
