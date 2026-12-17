use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{OFFER_READ, PERSON_READ, STRUCTURE_MANAGE};

/// Spazio (aula, campo, sala, la palestra e le sue metà), con le impostazioni di prenotazione.
// `tags` (jsonb) non c'è: si legge e si scrive in SQL.
// `space_closure` e `space_occupation` restano senza modello (l'occupazione ha il vincolo di esclusione).
#[model(table = "space")]
pub struct Space {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub section_id: Uuid,
    pub parent_space_id: Option<Uuid>,
    pub code: String,
    pub name_i18n: Value,
    pub capacity: Option<i32>,
    #[default]
    pub active: bool,
    #[default]
    pub created_at: Timestamp,
    pub party_min: Option<i32>,
    pub party_max: Option<i32>,
    pub opening_hours: Option<Value>,
    pub booking_rules: Option<Value>,
    #[default]
    pub booking_form: Value,
    /// `public`, `registered`, `members`.
    #[default]
    pub booking_access: String,
    pub booking_condition: Option<Value>,
    pub shared_capacity: Option<i32>,
    pub price_list_id: Option<Uuid>,
    #[default]
    pub closed_on_holidays: bool,
    #[default]
    pub kind: String,
    pub description: Option<String>,
    pub location: Option<String>,
    /// `draft`, `published`, `hidden`, `closed`, `cancelled`.
    #[default]
    pub booking_status: String,
    #[default]
    pub codes_per_person: bool,
    /// In primo piano nella home del portale.
    #[default]
    pub featured: bool,
}

/// Periodo di apertura o di chiusura di uno spazio.
#[model(table = "space_period")]
pub struct SpacePeriod {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub space_id: Uuid,
    pub code: String,
    pub name: String,
    /// `open` o `closed`.
    pub kind: String,
    pub starts_on: Date,
    pub ends_on: Date,
    #[default]
    pub yearly: bool,
    #[default]
    pub hours: Value,
    pub price_list_id: Option<Uuid>,
    #[default]
    pub sort: i16,
}

/// Spazi, chiusure, impostazioni di prenotazione e liste d'ingresso.
pub struct SpacePolicy;

#[policy]
impl SpacePolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    /// L'elenco degli spazi serve anche a chi mette gli orari delle attività.
    pub async fn list(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits_any(&[PERSON_READ, OFFER_READ]).await
    }

    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}
