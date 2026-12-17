//! Le occorrenze del registro: elencare, vedere, togliere quelle fuori calendario e registrarle
//! (stato, presenze, contenuti). La logica del registro è in `actions::register`.

use crate::http::Query;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offer_types::{AttendanceState, OccurrenceState};
use crate::actions::register::{
    OccurrenceRow, RosterEntry, may_add, roster, states_of, with_labels,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Occurrence, OccurrencePolicy, RecoveryCredit};
use crate::permissions::{OFFER_READ, PERSON_READ, beyond_own, has};
use crate::support::time::to_utc;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    #[param(nullable)]
    pub offer_id: Option<Uuid>,
    /// Solo le mie, come insegnante.
    #[default]
    pub mine: bool,
}

/// Occorrenze di un periodo: chi ha `person.read` o `offer.read` le vede tutte, gli altri solo le proprie
/// come insegnante.
#[utoipa::path(get, path = "/occurrences", tag = "register", params(ListQuery),
    security(("session" = [])), responses((status = 200, body = Vec<OccurrenceRow>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> laravel::Result<Json<Vec<OccurrenceRow>>> {
    let all = beyond_own(current.id, &[PERSON_READ, OFFER_READ]).await?;
    let rows = crate::actions::data::occurrences::list(
        &current.tenant.default_locale,
        to_utc(q.from),
        to_utc(q.to),
        q.offer_id,
        q.mine,
        current.person_id,
        all,
    )
    .await?;
    Ok(Json(with_labels(rows)))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OccurrenceDetail {
    pub occurrence: OccurrenceRow,
    pub content: Value,
    /// Solo per l'insegnante e chi ha `occurrence.record`.
    pub private_note: Option<String>,
    pub states: Vec<OccurrenceState>,
    pub attendance_states: Vec<AttendanceState>,
    /// Chi partecipa quel giorno: iscritti vivi e non sospesi, più chi ha già una presenza.
    pub roster: Vec<RosterEntry>,
    pub can_record: bool,
    /// Può concedere un recupero fuori regola (`recovery.grant`).
    pub can_grant: bool,
    /// Diritti al recupero che questa lezione ha dato e nessuno ha ancora usato.
    pub open_credits: i64,
    /// Le lezioni che la recuperano.
    pub recovered_by: Vec<Uuid>,
    /// La lezione che recupera, se è un recupero.
    pub recovers: Option<Uuid>,
}

/// Un'occorrenza con chi partecipa e le presenze. L'insegnante vede le sue; chi ha `person.read` o
/// `offer.read` tutte.
#[utoipa::path(get, path = "/occurrences/{occurrence}", tag = "register", params(("occurrence" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = OccurrenceDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    o: Occurrence,
) -> laravel::Result<Json<OccurrenceDetail>> {
    let id = o.id;
    current.authorize(OccurrencePolicy::view, &o).await?;
    let can_record = OccurrencePolicy::records(&current, &o).await?;
    let occurrence =
        crate::actions::data::occurrences::find(&current.tenant.default_locale, id).await?;
    let open_credits = RecoveryCredit::query()
        .filter(RecoveryCredit::source_occurrence_id.eq(id) & RecoveryCredit::status.eq("open"))
        .count()
        .await? as i64;
    let recovered_by = Occurrence::query()
        .filter(Occurrence::recovers_occurrence_id.eq(id))
        .order_by(Occurrence::starts_at)
        .pluck(Occurrence::id)
        .await?;
    let (states, attendance_states) = states_of(occurrence.offer_id).await?;
    let roster = roster(id).await?;
    let can_grant = can_record && has(current.id, crate::permissions::RECOVERY_GRANT).await?;
    Ok(Json(OccurrenceDetail {
        occurrence: with_labels(vec![occurrence]).remove(0),
        content: o.content,
        private_note: o.private_note.filter(|_| can_record),
        states,
        attendance_states,
        roster,
        can_record,
        can_grant,
        open_credits,
        recovered_by,
        recovers: o.recovers_occurrence_id,
    }))
}

/// Toglie una lezione fuori calendario ancora da registrare (inserita per sbaglio). Le lezioni
/// del calendario non si tolgono: si registrano come non svolte. Stessi permessi della creazione.
#[utoipa::path(delete, path = "/occurrences/{occurrence}", tag = "register", params(("occurrence" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid`"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount, o: Occurrence) -> laravel::Result<NoContent> {
    let id = o.id;
    may_add(&current, o.offer_id, o.staff_person_id).await?;
    let recorded =
        o.recorded_at.is_some() || crate::actions::data::occurrences::has_attendance(id).await?;
    if o.origin != "extra" || recorded {
        return Err(AppError::OccurrenceInvalid(
            "si tolgono solo le lezioni fuori calendario non ancora registrate".into(),
        )
        .into());
    }
    crate::actions::spaces::release("occurrence", id).await?;
    o.delete().await?;
    Ok(NoContent)
}
