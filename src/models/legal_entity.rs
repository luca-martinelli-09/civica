use laravel::auth::{Access, policy};
use laravel::model::{HasMany, HasOne, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::models::{Branding, LegalEntityRegistration};
use crate::permissions::STRUCTURE_MANAGE;

/// Entità giuridica dell'ente (associazione, ramo ETS…), con forma e dati fiscali.
#[model(table = "legal_entity")]
pub struct LegalEntity {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub legal_form: String,
    #[default]
    pub ets_branch: bool,
    pub tax_code: String,
    pub vat_number: Option<String>,
    pub address: Option<String>,
    #[default]
    pub fiscal_year_start_month: i16,
    #[default]
    pub stamp_duty: String,
    pub stamp_duty_text: Option<String>,
    pub credit_validity_months: Option<i16>,
    pub sepa_iban: Option<String>,
    /// Lo statuto ammette altri enti come soci (art. 35 c. 3 CTS); il limite non si controlla.
    #[default]
    pub admits_entity_members: bool,
    pub payment_instructions: Option<String>,
    /// Prefisso delle ricevute, la loro serie: vuoto = nessuno.
    #[default]
    pub receipt_prefix: String,
    /// Prefisso delle fatture, la loro serie: vuoto = nessuno.
    #[default]
    pub invoice_prefix: String,
    /// I metodi accesi per chi paga da fuori (`actions::payment_methods`).
    #[default]
    pub payment_methods: Value,
    #[default]
    pub created_at: Timestamp,

    #[has_many]
    pub registrations: HasMany<LegalEntityRegistration>,
    #[has_one]
    pub branding: HasOne<Option<Branding>>,
}

pub struct LegalEntityPolicy;

#[policy]
impl LegalEntityPolicy {
    /// Struttura dell'ente: entità, tipi di unità, unità e stagioni.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
