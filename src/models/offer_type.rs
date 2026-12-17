use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{OFFER_READ, PERSON_READ, STRUCTURE_MANAGE};

/// Tipo di offerta (corso, squadra, turno, tesseramento…) con gli stati del registro e le
/// politiche che le sue offerte ereditano.
#[model(table = "offer_type")]
pub struct OfferType {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name_i18n: Value,
    /// `group`, `individual`, `shifts`, `membership`.
    pub delivery: String,
    pub attendance_states: Option<Value>,
    pub occurrence_states: Option<Value>,
    #[default]
    pub active: bool,
    pub guardian_signature_rule: Option<String>,
    pub dunning_policy: Option<Value>,
    pub suspension_policy: Option<Value>,
    pub deduction_rule_code: Option<String>,
    pub refund_policy: Option<Value>,
    pub occurrence_policy: Option<Value>,
}

pub struct OfferTypePolicy;

#[policy]
impl OfferTypePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits_any(&[PERSON_READ, OFFER_READ]).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
