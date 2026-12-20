//! La registrazione di un'occorrenza: stato, presenze e contenuti della lezione.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::checks::enforce_attendance;
use crate::actions::register::{roster, staff_busy, states_of};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Occurrence, OccurrencePolicy, RecoveryCredit};
use crate::support::time::to_utc;

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct AttendanceInput {
    pub person_id: Uuid,
    pub status: String,
    pub note: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RecordInput {
    /// Autore di una registrazione offline. Impedisce di sincronizzarla con una sessione diversa.
    #[serde(default)]
    pub recorded_by: Option<Uuid>,
    /// Codice di uno stato del registro dell'offerta.
    pub state: String,
    #[serde(default)]
    pub attendances: Vec<AttendanceInput>,
    /// Argomento, compiti, nota per la famiglia.
    #[serde(default)]
    pub content: Option<Value>,
    pub private_note: Option<String>,
}

/// Registra un'occorrenza: stato, presenze, contenuti. Uno stato che non conta come svolta libera
/// spazio e insegnante; tornare a uno che conta li riprende, se sono ancora liberi.
#[utoipa::path(put, path = "/occurrences/{occurrence}/record", tag = "register", params(("occurrence" = Uuid, Path)),
    request_body = RecordInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(r): Valid<RecordInput>,
) -> laravel::Result<NoContent> {
    if r.recorded_by.is_some_and(|id| id != current.id) {
        return Err(AppError::Forbidden("register.record").into());
    }
    let mut o = Occurrence::query()
        .filter(Occurrence::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    current.authorize(OccurrencePolicy::record, &o).await?;
    let (offer, space, was_active) = (o.offer_id, o.space_id, o.active);
    let (start, end) = (to_utc(o.starts_at), to_utc(o.ends_at));
    let (states, attendance_states) = states_of(offer).await?;
    let chosen = states
        .iter()
        .find(|s| s.code == r.state)
        .ok_or_else(|| AppError::OccurrenceInvalid(format!("stato {}", r.state)))?;
    let roster = roster(id).await?;
    for a in &r.attendances {
        let Some(state) = attendance_states.iter().find(|s| s.code == a.status) else {
            return Err(AppError::OccurrenceInvalid(format!("presenza {}", a.status)).into());
        };
        let Some(entry) = roster.iter().find(|p| p.person_id == a.person_id) else {
            return Err(AppError::OccurrenceInvalid("persona fuori dall'elenco".into()).into());
        };
        // il registro si salva tutto insieme: si controlla solo chi cambia
        if entry.status.as_deref() != Some(a.status.as_str()) {
            enforce_attendance(a.person_id, state.counts_as_present).await?;
        }
    }
    let content = r
        .content
        .unwrap_or_else(|| Value::Object(Default::default()));
    if !content.is_object() {
        return Err(AppError::OccurrenceInvalid("contenuti".into()).into());
    }
    let active = chosen.counts_as_held;
    let private_note = r
        .private_note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    update!(o {
        state: &chosen.code,
        active,
        content,
        private_note,
        recorded_at: laravel::now(),
        recorded_by_account_id: current.id,
    })
    .await
    .map_err(staff_busy)?;
    if let Some(space) = space {
        match (was_active, active) {
            (true, false) => crate::actions::spaces::release("occurrence", id).await?,
            (false, true) => {
                crate::actions::spaces::occupy(space, start, end, "occurrence", id).await?
            }
            _ => {}
        }
    }
    crate::actions::data::occurrences::clear_attendance(id).await?;
    for a in &r.attendances {
        crate::actions::data::occurrences::add_attendance(
            id,
            a.person_id,
            &a.status,
            a.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
        )
        .await?;
    }
    // un recupero a ciascuno; cambiando idea i diritti non ancora usati decadono
    if chosen.generates_recovery {
        crate::actions::data::occurrences::grant_recoveries(id).await?;
    } else {
        update!(RecoveryCredit::query().filter(
            RecoveryCredit::source_occurrence_id.eq(id)
                & RecoveryCredit::status.eq("open")
                & RecoveryCredit::reason.eq("cancelled_by_staff")
        ) {
            status: "void",
        })
        .await?;
    }
    Ok(NoContent)
}
