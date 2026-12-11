use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Gruppo di campi personalizzati di un'entità (`person`, `organization`, `party` = entrambe,
/// `relationship`, `asset`).
// i campi (`custom_field_def`) restano in SQL: `read_roles` è un array di testo, che i modelli non hanno
#[model(table = "custom_field_group")]
pub struct CustomFieldGroup {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    #[default]
    pub entity: String,
    pub name_i18n: serde_json::Value,
    #[default]
    pub sort: i32,
    #[default]
    pub active: bool,
    /// Solo per i beni: vuota = il gruppo vale per i beni di ogni categoria.
    pub asset_category_id: Option<Uuid>,
}

pub struct CustomFieldGroupPolicy;

#[policy]
impl CustomFieldGroupPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }

    pub async fn update(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
