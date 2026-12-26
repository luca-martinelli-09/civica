//! Le lezioni e le presenze di un'iscrizione, per la scheda Presenze: si leggono tutte (passate e
//! future) e chi registra la lezione ne segna la presenza da qui, una o più alla volta.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use std::collections::HashMap;
use uuid::Uuid;

use crate::actions::data::enrollment_attendance::Mark;
use crate::actions::offer_types::AttendanceState;
use crate::actions::register::{lessons_of_enrollment, mark, states_of};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Enrollment, EnrollmentPolicy};
use crate::permissions::{OCCURRENCE_RECORD, covers_offer};

/// Una lezione dell'iscrizione con la presenza della persona.
#[derive(Serialize, utoipa::ToSchema)]
pub struct EnrollmentLesson {
    pub id: Uuid,
    /// `schedule`, `recovery`, `extra`.
    pub origin: String,
    pub starts_at: chrono::DateTime<chrono::Utc>,
    pub ends_at: chrono::DateTime<chrono::Utc>,
    pub staff_name: Option<String>,
    pub space_name: Option<String>,
    /// Lo stato della lezione nel registro; null = da registrare.
    pub state: Option<String>,
    pub state_label: Option<String>,
    /// La lezione si svolge (o è ancora da registrare): solo qui la presenza ha senso.
    pub active: bool,
    /// Il codice della presenza, se segnata.
    pub status: Option<String>,
    pub note: Option<String>,
    /// La famiglia ha avvisato dell'assenza dal portale.
    pub notified: bool,
    /// Chi guarda può segnare la presenza: insegna la lezione o ha `occurrence.record`.
    pub can_record: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EnrollmentLessons {
    /// Gli stati di presenza del tipo di offerta (o i predefiniti), nell'ordine del tipo.
    pub states: Vec<AttendanceState>,
    pub lessons: Vec<EnrollmentLesson>,
}

/// Le lezioni dell'iscrizione, dalla più vecchia, con la presenza, la nota e l'avviso d'assenza.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}/attendance", tag = "register",
    params(("enrollment" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = EnrollmentLessons),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    enrollment: Enrollment,
) -> laravel::Result<Json<EnrollmentLessons>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let rows = lessons_of_enrollment(&current.tenant.default_locale, &enrollment).await?;
    let (_, states) = states_of(enrollment.offer_id).await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let marks =
        crate::actions::data::enrollment_attendance::marks(enrollment.person_id, &ids).await?;
    let marks: HashMap<Uuid, Mark> = marks.into_iter().map(|m| (m.occurrence_id, m)).collect();
    let notified =
        crate::actions::data::enrollment_attendance::notified(enrollment.person_id).await?;
    let all = covers_offer(current.id, &[OCCURRENCE_RECORD], enrollment.offer_id).await?;
    let lessons = rows
        .into_iter()
        .map(|r| {
            let m = marks.get(&r.id);
            EnrollmentLesson {
                id: r.id,
                origin: r.origin,
                starts_at: r.starts_at,
                ends_at: r.ends_at,
                can_record: all || r.staff_person_id == Some(current.person_id),
                staff_name: r.staff_name,
                space_name: r.space_name,
                state: r.state,
                state_label: r.state_label,
                active: r.active,
                status: m.map(|m| m.status.clone()),
                note: m.and_then(|m| m.note.clone()),
                notified: notified.contains(&r.id),
            }
        })
        .collect();
    Ok(Json(EnrollmentLessons { states, lessons }))
}

/// La presenza di una lezione.
#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct AttendanceChange {
    pub occurrence_id: Uuid,
    /// Codice di uno stato di presenza dell'offerta; null toglie la presenza.
    pub status: Option<String>,
    pub note: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AttendanceChanges {
    pub items: Vec<AttendanceChange>,
}

/// Lezioni in una richiesta al massimo: una stagione abbondante.
const MAX_ITEMS: usize = 500;

/// Segna (o toglie) la presenza della persona in una o più lezioni passate dell'iscrizione, con i
/// permessi e i controlli del registro: chi insegna la lezione o ha `occurrence.record`, uno stato
/// di presenza dell'offerta, una lezione svolta o da registrare (che diventa svolta). Tutto o
/// niente: un errore annulla anche le altre.
#[utoipa::path(put, path = "/enrollments/{enrollment}/attendance", tag = "register",
    params(("enrollment" = Uuid, Path)), request_body = AttendanceChanges, security(("session" = [])),
    responses((status = 204),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody, description = "iscrizione o lezione che non si vede o non si registra"),
              (status = 409, body = ErrorBody, description = "`occurrence.staff_busy`")))]
pub async fn update(
    current: CurrentAccount,
    enrollment: Enrollment,
    Valid(input): Valid<AttendanceChanges>,
) -> laravel::Result<NoContent> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    if input.items.is_empty() || input.items.len() > MAX_ITEMS {
        return Err(AppError::OccurrenceInvalid("da 1 a 500 lezioni".into()).into());
    }
    for c in &input.items {
        mark(
            &current,
            &enrollment,
            c.occurrence_id,
            c.status.as_deref(),
            c.note.as_deref(),
        )
        .await?;
    }
    Ok(NoContent)
}
