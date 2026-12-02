use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{PAYMENT_RECORD, WEBHOOK_MANAGE};

/// Prenotazione di uno spazio.
// `tags` (text[]) non c'è: i modelli non hanno le colonne array, si scrive in SQL.
#[model(table = "booking")]
pub struct Booking {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub space_id: Uuid,
    pub person_id: Uuid,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    #[default]
    pub party_size: i32,
    /// `held`, `pending`, `confirmed`, `waitlist`, `rejected`, `cancelled`, `no_show`.
    #[default]
    pub status: String,
    pub hold_expires_at: Option<Timestamp>,
    pub rate_applied: Option<Value>,
    pub charge_id: Option<Uuid>,
    pub cancel_reason: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
    #[default]
    pub answers: Value,
    #[default]
    pub attendees: Value,
    pub code: Option<String>,
    /// `online` o `on_site`.
    pub payment_method: Option<String>,
    #[default]
    pub needs_approval: bool,
    pub link_origin: Option<String>,
    pub checked_in_at: Option<Timestamp>,
}

impl Booking {
    /// Gli stati che occupano lo spazio (come `booking_flow::ACTIVE`, ancora usato dall'SQL).
    pub const ACTIVE: [&str; 3] = ["held", "pending", "confirmed"];

    /// Il totale pattuito (`rate_applied.total_cents`), 0 senza tariffa.
    pub fn total_cents(&self) -> i64 {
        self.rate_applied
            .as_ref()
            .and_then(|r| r.get("total_cents"))
            .and_then(Value::as_i64)
            .unwrap_or(0)
    }
}

/// Un altro giocatore della prenotazione, con la sua quota se è divisa.
#[model(table = "booking_participant")]
pub struct BookingParticipant {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub booking_id: Uuid,
    pub person_id: Uuid,
    pub share_charge_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,
}

/// Il codice d'ingresso di una persona della prenotazione.
#[model(table = "booking_pass")]
pub struct BookingPass {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub booking_id: Uuid,
    pub seq: i16,
    pub code: String,
    pub holder: String,
}

/// Titolo d'ingresso (carnet o abbonamento).
// `space_ids` (uuid[]) non c'è: si legge e si scrive in SQL.
#[model(table = "pass")]
pub struct Pass {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub enrollment_id: Uuid,
    pub person_id: Uuid,
    pub units_total: Option<i32>,
    pub valid_from: Date,
    pub valid_to: Date,
    #[default]
    pub created_at: Timestamp,
}

/// Ingressi del titolo usati da una prenotazione.
#[model(table = "pass_use")]
pub struct PassUse {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub pass_id: Uuid,
    pub booking_id: Uuid,
    #[default]
    pub units: i16,
    #[default]
    pub used_at: Timestamp,
}

/// Lista d'ingresso di uno spazio.
#[model(table = "checkin_list")]
pub struct CheckinList {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub space_id: Uuid,
    pub code: String,
    pub name: String,
    #[default]
    pub allow_offline: bool,
}

/// Codice d'accesso a scadenza dei volontari di una lista (solo l'hash).
#[model(table = "checkin_access")]
pub struct CheckinAccess {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub checkin_list_id: Uuid,
    pub label: String,
    pub code_hash: Vec<u8>,
    #[default]
    pub valid_from: Timestamp,
    pub valid_until: Timestamp,
    pub created_by_account_id: Option<Uuid>,
    pub revoked_at: Option<Timestamp>,
}

/// Passaggio di una prenotazione (o di una sua persona) da una lista.
#[model(table = "checkin")]
pub struct Checkin {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub checkin_list_id: Uuid,
    pub booking_id: Uuid,
    #[default]
    pub at: Timestamp,
    pub by_account_id: Option<Uuid>,
    pub checkin_access_id: Option<Uuid>,
    pub device_id: Option<String>,
    pub synced_at: Option<Timestamp>,
    /// `duplicate`: lo stesso biglietto passato due volte.
    pub conflict: Option<String>,
    pub booking_pass_id: Option<Uuid>,
}

/// Webhook in entrata: un link segreto (solo l'hash) che fa passare una prenotazione da una lista.
#[model(table = "inbound_hook")]
pub struct InboundHook {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub name: String,
    pub token_hash: Vec<u8>,
    /// `checkin`.
    pub action: String,
    pub checkin_list_id: Option<Uuid>,
    #[default]
    pub active: bool,
    #[default]
    pub created_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    #[default]
    pub uses: i32,
}

/// La segreteria delle prenotazioni.
pub struct BookingPolicy;

#[policy]
impl BookingPolicy {
    /// Conferme, rifiuti, cambi e esportazioni: `payment.record`.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PAYMENT_RECORD).await
    }
}

/// I webhook in entrata.
pub struct InboundHookPolicy;

#[policy]
impl InboundHookPolicy {
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(WEBHOOK_MANAGE).await
    }
}
