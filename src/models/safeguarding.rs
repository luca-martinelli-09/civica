use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::auth::CurrentAccount;
use crate::models::Person;
use crate::permissions::SAFEGUARDING_MANAGE;

/// Responsabile della protezione dei minori di un'entità; quello in carica non ha `valid_to`.
#[model(table = "safeguarding_officer")]
pub struct SafeguardingOfficer {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    #[default]
    pub valid_from: Date,
    pub valid_to: Option<Date>,
    pub contact_email: Option<String>,
    /// Nome e recapito sulla pagina pubblica dell'ente.
    #[default]
    pub public: bool,

    #[belongs_to]
    pub person: BelongsTo<Person>,
}

impl SafeguardingOfficer {
    /// Il recapito per le segnalazioni: il suo, altrimenti l'email della persona (caricata).
    pub fn contact(&self) -> Option<String> {
        self.contact_email
            .clone()
            .or_else(|| self.person.email.clone())
    }
}

/// Codice di condotta di un'entità, a versioni.
#[model(table = "conduct_code")]
pub struct ConductCode {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub version: i32,
    pub title: String,
    pub body: String,
    #[default]
    pub published_on: Date,
    /// Dopo quanti mesi l'accettazione va rinnovata.
    pub renew_months: Option<i32>,
}

/// Accettazione di una versione del codice, dal portale o su carta.
#[model(table = "conduct_acceptance")]
pub struct ConductAcceptance {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub conduct_code_id: Uuid,
    pub person_id: Uuid,
    #[default]
    pub accepted_at: Timestamp,
    /// `portal` o `paper`.
    pub channel: String,
    pub recorded_by_account_id: Option<Uuid>,
}

/// Segnalazione riservata, con il testo cifrato: la legge solo il responsabile in carica.
// Senza trigger di audit e, se anonima, senza chi scrive: le letture si registrano a mano.
#[model(table = "safeguarding_report")]
pub struct SafeguardingReport {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    #[default]
    pub submitted_at: Timestamp,
    pub reporter_person_id: Option<Uuid>,
    #[serde(skip)]
    pub body_enc: Vec<u8>,
    /// `received`, `in_progress`, `closed`.
    #[default]
    pub status: String,
    pub handled_by_person_id: Option<Uuid>,
}

/// Responsabili e codice di condotta: `safeguarding.manage`. Le segnalazioni non passano da
/// qui: solo il responsabile in carica, con un filtro nella query, nemmeno l'amministratore.
pub struct SafeguardingPolicy;

#[policy]
impl SafeguardingPolicy {
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(SAFEGUARDING_MANAGE).await
    }
}
