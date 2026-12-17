//! Presenze dal portale: l'insegnante mostra un QR che cambia ogni pochi minuti, la famiglia lo
//! inquadra e segna presente chi è nell'elenco della lezione. La presenza resta «dal portale» finché
//! l'insegnante non registra la lezione, confermandola o correggendola.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::actions::register::{enrollment_in, states_of};
use crate::error::AppError;
use crate::models::Occurrence;
use crate::sql::Fetch as _;
use crate::support::time::{now_utc, to_utc};

const PURPOSE: &str = "presenza";
/// Ogni quanto cambia il codice.
const SLOT_SECONDS: i64 = 300;
/// Per quanti intervalli vale dopo il suo: il tempo di accedere al portale.
const GRACE_SLOTS: i64 = 2;
/// Da quanti minuti prima dell'inizio ci si può segnare; fino alla fine della lezione.
const OPENS_MINUTES: i64 = 30;

fn invalid(why: &str) -> AppError {
    AppError::OccurrenceInvalid(why.into())
}

fn slot(at: DateTime<Utc>) -> i64 {
    at.timestamp().div_euclid(SLOT_SECONDS)
}

/// Il codice della lezione in questo momento, e quando il prossimo prende il suo posto.
pub(crate) fn code(tenant: Uuid, occurrence: Uuid, at: DateTime<Utc>) -> (String, DateTime<Utc>) {
    let slot = slot(at);
    let id = format!("{}.{slot}", occurrence.simple());
    let signature = crate::crypto::sign_link(tenant, PURPOSE, &id);
    let next = DateTime::from_timestamp((slot + 1) * SLOT_SECONDS, 0).unwrap_or(at);
    (format!("{id}.{signature}"), next)
}

/// La lezione di un codice ancora buono.
fn read(tenant: Uuid, code: &str, at: DateTime<Utc>) -> Option<Uuid> {
    let (id, signature) = code.rsplit_once('.')?;
    let (occurrence, made) = id.split_once('.')?;
    let age = slot(at) - made.parse::<i64>().ok()?;
    ((0..=GRACE_SLOTS).contains(&age) && crate::crypto::link_ok(tenant, PURPOSE, id, signature))
        .then(|| Uuid::parse_str(occurrence).ok())?
}

/// Ci si può segnare adesso: dalla mezz'ora prima alla fine, in una lezione che non è annullata.
pub(crate) fn open(o: &Occurrence) -> bool {
    let now = now_utc();
    o.active
        && now >= to_utc(o.starts_at) - Duration::minutes(OPENS_MINUTES)
        && now <= to_utc(o.ends_at)
}

/// La lezione del codice inquadrato, se il codice vale e ci si può ancora segnare.
pub(crate) async fn lesson(tenant: Uuid, code: &str) -> Result<Occurrence, AppError> {
    let id = read(tenant, code.trim(), now_utc())
        .ok_or_else(|| invalid("codice scaduto: inquadra di nuovo il QR"))?;
    let o = Occurrence::find(id).await?.ok_or(AppError::NotFound)?;
    if !open(&o) {
        return Err(invalid("la lezione non è in corso"));
    }
    Ok(o)
}

/// Segna presente una persona dell'elenco; una presenza che c'è già (dell'insegnante o dal portale)
/// resta com'è.
pub(crate) async fn check_in(o: &Occurrence, person: Uuid) -> Result<(), AppError> {
    if enrollment_in(o.id, person).await?.is_none() {
        return Err(invalid("persona fuori dall'elenco"));
    }
    let (_, states) = states_of(o.offer_id).await?;
    let present = states
        .iter()
        .find(|s| s.counts_as_present)
        .ok_or_else(|| invalid("nessuno stato di presenza"))?;
    // SQL: `on conflict do nothing` sulla chiave (ente, lezione, persona)
    let added = crate::sql::query(
        "insert into attendance (occurrence_id, person_id, status, checked_in_at)
         values ($1, $2, $3, (now() at time zone 'utc')) on conflict (tenant_id, occurrence_id, person_id) do nothing",
    )
    .bind(o.id)
    .bind(person)
    .bind(&present.code)
    .exec()
    .await?;
    // un errore annulla la richiesta, e con lei la presenza appena scritta
    if added > 0 {
        crate::actions::checks::enforce_attendance(person, true).await?;
    }
    Ok(())
}
