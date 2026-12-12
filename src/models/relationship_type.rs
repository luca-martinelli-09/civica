use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Tipo di rapporto con l'ente (staff, volontario, animatore), con i suoi requisiti d'età.
#[model(table = "relationship_type")]
pub struct RelationshipType {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name_i18n: serde_json::Value,
    pub min_age: Option<i16>,
    /// Sotto questa età serve l'autorizzazione di un tutore che può firmare.
    pub guardian_consent_under: Option<i16>,
    /// `one`, `one_with_declaration`, `both`: quanti tutori devono autorizzare.
    #[default]
    pub guardian_consent_rule: String,
    #[default]
    pub active: bool,
}

pub struct RelationshipTypePolicy;

#[policy]
impl RelationshipTypePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }

    pub async fn update(
        account: &CurrentAccount,
        _kind: &RelationshipType,
    ) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
