use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{OFFER_MANAGE, PERSON_READ, STRUCTURE_MANAGE};

/// Voce di listino di un'offerta: punta a una voce d'entrata dell'ente o a una natura del catalogo.
#[model(table = "offer_price")]
pub struct OfferPrice {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub offer_id: Uuid,
    pub kind: Option<String>,
    pub label_i18n: Value,
    pub amount_cents: i64,
    pub installment_plan_id: Option<Uuid>,
    #[default]
    pub mandatory: bool,
    pub code: String,
    pub revenue_category_id: Option<Uuid>,
    pub revenue_nature_code: Option<String>,
    #[default]
    pub discountable: bool,
    #[default]
    pub refundable: bool,
    #[default]
    pub deductible: bool,
    pub pay_what_you_want_min_cents: Option<i64>,
    pub participant_category: Option<String>,
    #[default]
    pub sort: i16,
    pub section_split: Option<Value>,
    pub membership_type_id: Option<Uuid>,
    pub membership_category: Option<String>,
}

pub struct PricePolicy;

#[policy]
impl PricePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    /// Listini delle offerte e regole di prezzo.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(OFFER_MANAGE).await
    }

    /// Voci d'entrata e tariffari dell'ente.
    pub async fn configure(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
