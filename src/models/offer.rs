use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{OFFER_MANAGE, OFFER_READ, PERSON_READ, beyond_own};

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
    /// Il posto nel portale e sulle pagine pubbliche; vuoto = dopo quelle ordinate, per nome.
    pub sort: Option<i32>,
    /// Il testo al posto di «da X €» sulla scheda del portale.
    pub price_label: Option<String>,
    /// La scheda del portale non mostra il prezzo.
    #[default]
    pub price_hidden: bool,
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

    /// L'elenco, l'attività e i suoi insegnanti, orari e iscritti: `person.read` o `offer.read`.
    pub async fn browse(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits_any(&[PERSON_READ, OFFER_READ]).await
    }

    /// Come `browse`; con un ruolo che arriva solo a chi segue, le sole attività in cui insegna.
    pub async fn view(account: &CurrentAccount, offer: &Uuid) -> laravel::Result<Access> {
        let access = Self::browse(account).await?;
        if !access.allowed() || beyond_own(account.id, &[PERSON_READ, OFFER_READ]).await? {
            return Ok(access);
        }
        let taught = crate::actions::data::teaching::offers(account.person_id).await?;
        Ok(if taught.contains(offer) {
            access
        } else {
            Access::deny_as_not_found()
        })
    }

    /// Insegnanti e calendari: `offer.manage`, o `assignment.write` su tutto l'ente.
    pub async fn schedule(account: &CurrentAccount) -> laravel::Result<Access> {
        if account.tenant.backoffice
            && crate::permissions::everywhere(account.id, crate::permissions::ASSIGNMENT_WRITE)
                .await?
        {
            return Ok(Access::allow());
        }
        account.permits(OFFER_MANAGE).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(OFFER_MANAGE).await
    }
}
