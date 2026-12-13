//! Le occorrenze del registro: elencare, vedere, togliere quelle fuori calendario e registrarle
//! (stato, presenze, contenuti). La logica del registro è in `actions::register`.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offer_types::{AttendanceState, OccurrenceState};
use crate::actions::register::{
    OccurrenceRow, RosterEntry, may_add, roster, staff_busy, states_of, with_labels,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Occurrence, OccurrencePolicy, RecoveryCredit};
use crate::pagination::{FilterChoice, PageQuery};
use crate::permissions::{PERSON_READ, has};
use crate::support::time::to_utc;

pub use crate::actions::data::occurrences::PagedQuery;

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

/// Occorrenze di un periodo: chi ha `person.read` le vede tutte, gli altri solo le proprie
/// come insegnante.
#[utoipa::path(get, path = "/occurrences", tag = "register", params(ListQuery),
    security(("session" = [])), responses((status = 200, body = Vec<OccurrenceRow>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> laravel::Result<Json<Vec<OccurrenceRow>>> {
    let all = has(current.id, PERSON_READ).await?;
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

/// Una pagina delle occorrenze del periodo, con le scelte dei filtri.
#[derive(Serialize, utoipa::ToSchema)]
pub struct OccurrencePage {
    pub items: Vec<OccurrenceRow>,
    /// Occorrenze in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Le offerte delle occorrenze del periodo, per nome.
    pub offers: Vec<FilterChoice>,
    /// Chi insegna nelle occorrenze del periodo, per nome.
    pub teachers: Vec<FilterChoice>,
}

/// Le occorrenze di un periodo a pagine, per ora e offerta, coi filtri del registro: chi ha
/// `person.read` le vede tutte, gli altri solo le proprie come insegnante.
#[utoipa::path(get, path = "/occurrences/paged", tag = "register", params(PagedQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = OccurrencePage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn paged(
    current: CurrentAccount,
    Query(q): Query<PagedQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<OccurrencePage>> {
    let all = has(current.id, PERSON_READ).await?;
    let locale = &current.tenant.default_locale;
    let (rows, total) =
        crate::actions::data::occurrences::page(&q, &page, locale, current.person_id, all).await?;
    let (offers, teachers) =
        crate::actions::data::occurrences::filter_choices(&q, locale, current.person_id, all)
            .await?;
    Ok(Json(OccurrencePage {
        items: with_labels(rows),
        total,
        page: page.page(),
        per_page: page.per_page(),
        offers,
        teachers,
    }))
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

/// Un'occorrenza con chi partecipa e le presenze. L'insegnante vede le sue; chi ha `person.read`
/// tutte.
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
    /// Codice di uno stato del registro dell'offerta.
    pub state: String,
    #[serde(default)]
    pub attendances: Vec<AttendanceInput>,
    /// Argomento, compiti, nota per la famiglia.
    #[serde(default)]
    pub content: Option<Value>,
    pub private_note: Option<String>,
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

/// Registra un'occorrenza: stato, presenze, contenuti. Uno stato che non conta come svolta libera
/// spazio e insegnante; tornare a uno che conta li riprende, se sono ancora liberi.
#[utoipa::path(put, path = "/occurrences/{occurrence}/record", tag = "register", params(("occurrence" = Uuid, Path)),
    request_body = RecordInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn record(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(r): Valid<RecordInput>,
) -> laravel::Result<NoContent> {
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
    let roster: Vec<Uuid> = roster(id).await?.into_iter().map(|p| p.person_id).collect();
    for a in &r.attendances {
        if !attendance_states.iter().any(|s| s.code == a.status) {
            return Err(AppError::OccurrenceInvalid(format!("presenza {}", a.status)).into());
        }
        if !roster.contains(&a.person_id) {
            return Err(AppError::OccurrenceInvalid("persona fuori dall'elenco".into()).into());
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
