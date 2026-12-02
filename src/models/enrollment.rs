use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::models::Person;
use crate::permissions::{ENROLLMENT_WRITE, PERSON_READ};

/// Stati di un'iscrizione che occupano un posto (come `offers::ALIVE`).
pub const ALIVE: [&str; 7] = [
    "active",
    "pending_payment",
    "pending_approval",
    "pending_signature",
    "place_offered",
    "trial",
    "suspended",
];

/// Stati di un'iscrizione finita: ritirata, trasferita o respinta.
pub const ENDED: [&str; 3] = ["withdrawn", "transferred", "rejected"];

/// Iscrizione di una persona a un'offerta.
#[model(table = "enrollment")]
pub struct Enrollment {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub offer_id: Uuid,
    pub person_id: Uuid,
    #[default]
    pub status: String,
    /// `online`, `desk`, `import`.
    #[default]
    pub channel: String,
    pub enrolled_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
    pub waitlisted_at: Option<Timestamp>,
    pub activated_at: Option<Timestamp>,
    pub withdrawn_at: Option<Timestamp>,
    pub withdrawal_reason: Option<String>,
    pub participant_category: Option<String>,
    #[default]
    pub custom: Value,
    pub ended_on: Option<Date>,
    pub place_offered_until: Option<Timestamp>,
    pub parent_enrollment_id: Option<Uuid>,
    pub transferred_from_enrollment_id: Option<Uuid>,
    pub promo_code: Option<String>,

    #[belongs_to]
    pub person: BelongsTo<Person>,
}

impl Enrollment {
    /// Non ritirata, trasferita o respinta.
    pub fn is_open() -> laravel::db::Condition {
        Enrollment::status.is_not_in(ENDED)
    }

    /// Occupa un posto.
    pub fn takes_place() -> laravel::db::Condition {
        Enrollment::status.is_in(ALIVE)
    }

    /// Stati di chi frequenta le lezioni: attiva, in prova, sospesa. Anche l'SQL del registro e
    /// dell'insegnante legge questo elenco (legato come array), non una copia.
    pub const ATTENDING: [&str; 3] = ["active", "trial", "suspended"];

    /// Frequenta le lezioni (`ATTENDING`).
    pub fn attends() -> laravel::db::Condition {
        Enrollment::status.is_in(Self::ATTENDING)
    }
}

pub struct EnrollmentPolicy;

#[policy]
impl EnrollmentPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn write(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(ENROLLMENT_WRITE).await
    }
}
