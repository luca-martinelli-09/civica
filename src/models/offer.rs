use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{OFFER_MANAGE, PERSON_READ};

/// Offerta (corso, squadra, turno, gita, tesseramento, evento) di un'unità, con posti, lista
/// d'attesa e finestre d'iscrizione; le politiche assenti vengono dal tipo.
#[model(table = "offer")]
pub struct Offer {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub section_id: Uuid,
    pub season_id: Option<Uuid>,
    pub name_i18n: Value,
    pub description_i18n: Option<Value>,
    pub capacity: Option<i32>,
    #[default]
    pub waitlist_enabled: bool,
    #[default]
    pub requires_approval: bool,
    pub starts_on: Option<Date>,
    pub ends_on: Option<Date>,
    /// `draft`, `published`, `closed`, `archived`.
    #[default]
    pub status: String,
    pub code: Option<String>,
    pub offer_type_id: Option<Uuid>,
    #[default]
    pub enrollment_windows: Value,
    pub waitlist_offer_hours: Option<i32>,
    #[default]
    pub custom: Value,
    pub deleted_at: Option<Timestamp>,
    pub guardian_signature_rule: Option<String>,
    pub dunning_policy: Option<Value>,
    pub suspension_policy: Option<Value>,
    pub refund_policy: Option<Value>,
    pub occurrence_policy: Option<Value>,
    pub pass_rule: Option<Value>,
    #[default]
    pub loan_kit: Value,
    /// I metodi con cui si paga, fra quelli dell'entità; vuoto = tutti.
    #[default]
    pub payment_methods: Value,
    /// In primo piano nella home del portale.
    #[default]
    pub featured: bool,
}

impl Offer {
    /// Non nel cestino.
    pub fn is_kept() -> laravel::db::Condition {
        Offer::deleted_at.is_null()
    }
}

pub struct OfferPolicy;

#[policy]
impl OfferPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(OFFER_MANAGE).await
    }
}
