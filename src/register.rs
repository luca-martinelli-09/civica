//! Registro (analisi §5.8, §15.4): i calendari dell'offerta (ricorrenza RFC 5545 in ora locale,
//! con spazio e insegnante) generano le occorrenze; ogni occorrenza occupa lo spazio e
//! l'insegnante. L'insegnante registra stato, presenze e contenuti delle sue occorrenze; la
//! segreteria (permesso `occurrence.record`) di tutte. Gli stati vengono dal tipo di offerta.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Acquire, PgConnection};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::offer_types::{AttendanceState, OccurrenceState};
use crate::permissions::{OCCURRENCE_RECORD, OFFER_MANAGE, PERSON_READ, has};

const ZONE: &str = "Europe/Rome";

/// Calendario da espandere: id, inizio, minuti, regola, spazio, insegnante.
type Plan = (
    Uuid,
    NaiveDateTime,
    i32,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
);
/// Contenuti e recuperi di un'occorrenza.
type Extra = (Value, Option<String>, Option<Uuid>, i64, Vec<Uuid>);
/// Occorrenza da registrare: offerta, insegnante, spazio, inizio, fine, attiva.
type Facts = (
    Uuid,
    Option<Uuid>,
    Option<Uuid>,
    DateTime<Utc>,
    DateTime<Utc>,
    bool,
);

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Schedule {
    pub id: Uuid,
    /// Primo inizio, in ora locale.
    pub dtstart: NaiveDateTime,
    pub duration_minutes: i32,
    /// Regola RFC 5545 senza `DTSTART` (es. `FREQ=WEEKLY;BYDAY=MO,WE`); vuota = una volta sola.
    pub rrule: Option<String>,
    pub space_id: Option<Uuid>,
    pub space_name: Option<String>,
    pub staff_person_id: Option<Uuid>,
    pub staff_name: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ScheduleInput {
    pub dtstart: NaiveDateTime,
    pub duration_minutes: i32,
    pub rrule: Option<String>,
    pub space_id: Option<Uuid>,
    pub staff_person_id: Option<Uuid>,
}

/// Gli inizi di un calendario in `[from, to)`, con l'ora legale di Roma.
pub(crate) fn starts(
    dtstart: NaiveDateTime,
    rrule: Option<&str>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<DateTime<Utc>>, AppError> {
    let rule = rrule
        .filter(|r| !r.trim().is_empty())
        .unwrap_or("FREQ=DAILY;COUNT=1");
    let text = format!(
        "DTSTART;TZID={ZONE}:{}\nRRULE:{}",
        dtstart.format("%Y%m%dT%H%M%S"),
        rule.trim().trim_start_matches("RRULE:")
    );
    let set: rrule::RRuleSet = text
        .parse()
        .map_err(|e| AppError::OccurrenceInvalid(format!("ricorrenza: {e}")))?;
    let found = set
        .after(from.with_timezone(&rrule::Tz::UTC))
        .before(to.with_timezone(&rrule::Tz::UTC))
        .all(1000);
    Ok(found
        .dates
        .into_iter()
        .map(|d| d.with_timezone(&Utc))
        .filter(|d| *d >= from && *d < to)
        .collect())
}

const SCHEDULES: &str = "select c.id, c.dtstart, (extract(epoch from c.duration) / 60)::int as duration_minutes, c.rrule,
            c.space_id, coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as space_name,
            c.staff_person_id, nullif(concat_ws(' ', p.first_name, p.last_name), '') as staff_name
     from offer_schedule c
     left join space s on s.tenant_id = c.tenant_id and s.id = c.space_id
     left join person p on p.tenant_id = c.tenant_id and p.id = c.staff_person_id";

/// Calendari di un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{id}/schedules", tag = "register", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Schedule>)))]
pub async fn schedules(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Schedule>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{SCHEDULES} where c.offer_id = $1 order by c.dtstart"
    ))
    .bind(offer)
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Aggiunge un calendario all'offerta. Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers/{id}/schedules", tag = "register", params(("id" = Uuid, Path)),
    request_body = ScheduleInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)")))]
pub async fn add_schedule(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(c): Json<ScheduleInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if c.duration_minutes <= 0 {
        return Err(AppError::OccurrenceInvalid("durata".into()));
    }
    // la regola si prova subito, così un errore non arriva alla generazione
    starts(c.dtstart, c.rrule.as_deref(), Utc::now(), Utc::now())?;
    let mut tx = current.begin(&state.pool).await?;
    crate::teaching::require_course(&mut tx, &current, offer, c.staff_person_id).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into offer_schedule (offer_id, dtstart, duration, rrule, space_id, staff_person_id)
         values ($1, $2, make_interval(mins => $3), $4, $5, $6) returning id",
    )
    .bind(offer)
    .bind(c.dtstart)
    .bind(c.duration_minutes)
    .bind(c.rrule.as_deref().map(str::trim).filter(|r| !r.is_empty()))
    .bind(c.space_id)
    .bind(c.staff_person_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Toglie un calendario con le sue occorrenze future non registrate; quelle passate restano.
/// Permesso `offer.manage`.
#[utoipa::path(delete, path = "/offer-schedules/{id}", tag = "register", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove_schedule(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    let future: Vec<Uuid> = sqlx::query_scalar(
        "delete from occurrence where schedule_id = $1 and starts_at > now() and state is null returning id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for o in future {
        crate::spaces::release(&mut tx, "occurrence", o).await?;
    }
    let done = sqlx::query("delete from offer_schedule where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GenerateInput {
    /// Fino a questo giorno compreso; predefinita la fine dell'offerta, o 90 giorni.
    pub until: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Skipped {
    pub starts_at: DateTime<Utc>,
    /// `space.busy` (anche per una chiusura) o `occurrence.staff_busy`.
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Generated {
    pub created: usize,
    pub skipped: Vec<Skipped>,
}

/// Genera le occorrenze dei calendari dall'inizio dell'offerta (o da oggi). Ripetibile: quelle
/// che ci sono già restano; quelle con spazio o insegnante occupati si saltano e si elencano.
/// Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers/{id}/occurrences/generate", tag = "register",
    params(("id" = Uuid, Path)), request_body = GenerateInput, security(("session" = [])),
    responses((status = 200, body = Generated), (status = 404, body = ErrorBody)))]
pub async fn generate(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(g): Json<GenerateInput>,
) -> Result<Json<Generated>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    crate::teaching::require_course(&mut tx, &current, offer, Some(current.person_id)).await?;
    let (from, to): (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "select coalesce(starts_on, current_date)::timestamp at time zone 'Europe/Rome',
                (least(coalesce(ends_on, current_date + 90), coalesce($2, 'infinity'::date)) + 1)::timestamp
                    at time zone 'Europe/Rome'
         from offer where id = $1",
    )
    .bind(offer)
    .bind(g.until)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let plans: Vec<Plan> =
        sqlx::query_as(
            "select id, dtstart, (extract(epoch from duration) / 60)::int, rrule, space_id, staff_person_id
             from offer_schedule where offer_id = $1",
        )
        .bind(offer)
        .fetch_all(&mut *tx)
        .await?;
    let mut out = Generated {
        created: 0,
        skipped: vec![],
    };
    for (schedule, dtstart, minutes, rule, space, staff) in plans {
        for start in starts(dtstart, rule.as_deref(), from, to)? {
            let end = start + chrono::Duration::minutes(minutes.into());
            // ogni occorrenza nel suo savepoint: una occupata non ferma le altre
            let mut sp = tx.begin().await?;
            let made = place(
                &mut sp,
                offer,
                Source::Schedule(schedule),
                start,
                end,
                space,
                staff,
            )
            .await;
            match made {
                Ok(true) => {
                    sp.commit().await?;
                    out.created += 1;
                }
                Ok(false) => sp.commit().await?,
                Err(e @ (AppError::SpaceBusy | AppError::StaffBusy)) => {
                    sp.rollback().await?;
                    out.skipped.push(Skipped {
                        starts_at: start,
                        reason: e.code().into(),
                    });
                }
                Err(e) => return Err(e),
            }
        }
    }
    crate::holidays::apply(&mut tx, Some(offer)).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Da dove nasce un'occorrenza generata.
#[derive(Clone, Copy)]
pub(crate) enum Source {
    Schedule(Uuid),
    Assignment(Uuid),
}

/// Crea un'occorrenza del calendario o dell'assegnazione se non c'è già, con spazio e insegnante.
pub(crate) async fn place(
    conn: &mut PgConnection,
    offer: Uuid,
    source: Source,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    space: Option<Uuid>,
    staff: Option<Uuid>,
) -> Result<bool, AppError> {
    let (column, from) = match source {
        Source::Schedule(id) => ("schedule_id", id),
        Source::Assignment(id) => ("assignment_id", id),
    };
    let id: Option<Uuid> = sqlx::query_scalar(&format!(
        "insert into occurrence (offer_id, {column}, starts_at, ends_at, space_id, staff_person_id)
         values ($1, $2, $3, $4, $5, $6) on conflict (tenant_id, {column}, starts_at) do nothing returning id"
    ))
    .bind(offer)
    .bind(from)
    .bind(start)
    .bind(end)
    .bind(space)
    .bind(staff)
    .fetch_optional(&mut *conn)
    .await
    .map_err(staff_busy)?;
    let Some(id) = id else { return Ok(false) };
    if let Some(space) = space {
        crate::spaces::occupy(conn, space, start, end, "occurrence", id).await?;
    }
    Ok(true)
}

pub(crate) fn staff_busy(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23P01") => AppError::StaffBusy,
        _ => e.into(),
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ListQuery {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub offer_id: Option<Uuid>,
    /// Solo le mie, come insegnante.
    #[serde(default)]
    pub mine: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OccurrenceRow {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub origin: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub staff_person_id: Option<Uuid>,
    pub staff_name: Option<String>,
    pub space_name: Option<String>,
    /// L'allievo di una lezione individuale (assegnata o fuori calendario).
    pub pupil_name: Option<String>,
    /// Null = da registrare.
    pub state: Option<String>,
    #[sqlx(skip)]
    pub state_label: Option<String>,
    pub active: bool,
    #[serde(skip)]
    type_states: Option<Value>,
}

/// L'etichetta dello stato, dal tipo di offerta o dai predefiniti.
fn with_labels(rows: Vec<OccurrenceRow>) -> Vec<OccurrenceRow> {
    let defaults = crate::offer_types::default_occurrence();
    rows.into_iter()
        .map(|r| {
            let states: Vec<OccurrenceState> = r
                .type_states
                .clone()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_else(|| defaults.clone());
            let state_label = r.state.as_ref().map(|c| {
                states
                    .iter()
                    .find(|s| &s.code == c)
                    .map_or(c.clone(), |s| s.label.clone())
            });
            OccurrenceRow { state_label, ..r }
        })
        .collect()
}

const ROWS: &str = "select o.id, o.offer_id, coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name, o.origin,
            o.starts_at, o.ends_at, o.staff_person_id,
            nullif(concat_ws(' ', p.first_name, p.last_name), '') as staff_name,
            coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as space_name,
            (select concat_ws(' ', x.first_name, x.last_name) from enrollment e join person x on x.tenant_id = e.tenant_id and x.id = e.person_id
             where e.tenant_id = o.tenant_id
               and e.id = coalesce(o.enrollment_id, (select a.enrollment_id from assignment a where a.id = o.assignment_id))) as pupil_name,
            o.state, o.active, t.occurrence_states as type_states
     from occurrence o
     join offer f on f.tenant_id = o.tenant_id and f.id = o.offer_id
     left join offer_type t on t.tenant_id = f.tenant_id and t.id = f.offer_type_id
     left join person p on p.tenant_id = o.tenant_id and p.id = o.staff_person_id
     left join space s on s.tenant_id = o.tenant_id and s.id = o.space_id";

/// Le lezioni di oggi (ora italiana) di chi insegna, per la home.
pub(crate) async fn today_for(
    conn: &mut PgConnection,
    locale: &str,
    person: Uuid,
) -> Result<Vec<OccurrenceRow>, sqlx::Error> {
    let rows = sqlx::query_as(&format!(
        "{ROWS} where o.staff_person_id = $2 and o.active
                  and (o.starts_at at time zone 'Europe/Rome')::date = (now() at time zone 'Europe/Rome')::date
         order by o.starts_at"
    ))
    .bind(locale)
    .bind(person)
    .fetch_all(conn)
    .await?;
    Ok(with_labels(rows))
}

/// Occorrenze di un periodo: chi ha `person.read` le vede tutte, gli altri solo le proprie
/// come insegnante.
#[utoipa::path(get, path = "/occurrences", tag = "register", params(ListQuery),
    security(("session" = [])), responses((status = 200, body = Vec<OccurrenceRow>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<OccurrenceRow>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let all = has(&mut tx, current.id, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{ROWS} where o.starts_at < $3 and o.ends_at > $2 and ($4::uuid is null or o.offer_id = $4)
                  and (($5 and o.staff_person_id = $6) or (not $5 and ($7 or o.staff_person_id = $6)))
         order by o.starts_at, offer_name"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.from)
    .bind(q.to)
    .bind(q.offer_id)
    .bind(q.mine)
    .bind(current.person_id)
    .bind(all)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(with_labels(rows)))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RosterEntry {
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// Codice dello stato di presenza, se registrato.
    pub status: Option<String>,
    pub note: Option<String>,
    /// La famiglia ha avvisato dell'assenza dal portale.
    pub notified: bool,
    /// Il diritto al recupero che questa lezione ha dato alla persona: `open`, `used`, `expired`.
    pub recovery: Option<String>,
    /// Semaforo dei documenti a scadenza: `expired`, `expiring`, `ok`.
    pub document_light: Option<String>,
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

/// Stati del registro e delle presenze dell'offerta: quelli del tipo, o i predefiniti.
async fn states_of(
    conn: &mut PgConnection,
    offer: Uuid,
) -> Result<(Vec<OccurrenceState>, Vec<AttendanceState>), AppError> {
    let (occ, att): (Option<Value>, Option<Value>) = sqlx::query_as(
        "select t.occurrence_states, t.attendance_states
         from offer o left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where o.id = $1",
    )
    .bind(offer)
    .fetch_optional(conn)
    .await?
    .unwrap_or((None, None));
    let occ = occ
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_else(crate::offer_types::default_occurrence);
    let att = att
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_else(crate::offer_types::default_attendance);
    Ok((occ, att))
}

/// Può registrare: è l'insegnante dell'occorrenza o ha `occurrence.record`.
async fn may_record(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    staff: Option<Uuid>,
) -> Result<bool, AppError> {
    Ok(staff == Some(current.person_id) || has(conn, current.id, OCCURRENCE_RECORD).await?)
}

/// Un'occorrenza con chi partecipa e le presenze. L'insegnante vede le sue; chi ha `person.read`
/// tutte.
#[utoipa::path(get, path = "/occurrences/{id}", tag = "register", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = OccurrenceDetail), (status = 404, body = ErrorBody)))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<OccurrenceDetail>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let occurrence: OccurrenceRow = sqlx::query_as(&format!("{ROWS} where o.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let can_record = may_record(&mut tx, &current, occurrence.staff_person_id).await?;
    if !can_record && !has(&mut tx, current.id, PERSON_READ).await? {
        return Err(AppError::NotFound);
    }
    let (content, private_note, recovers, open_credits, recovered_by): Extra = sqlx::query_as(
        "select content, private_note, recovers_occurrence_id,
                (select count(*) from recovery_credit where source_occurrence_id = o.id and status = 'open'),
                array(select r.id from occurrence r where r.recovers_occurrence_id = o.id order by r.starts_at)
         from occurrence o where id = $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let (states, attendance_states) = states_of(&mut tx, occurrence.offer_id).await?;
    let roster = roster(&mut tx, id).await?;
    let can_grant =
        can_record && has(&mut tx, current.id, crate::permissions::RECOVERY_GRANT).await?;
    tx.commit().await?;
    Ok(Json(OccurrenceDetail {
        occurrence: with_labels(vec![occurrence]).remove(0),
        content,
        private_note: private_note.filter(|_| can_record),
        states,
        attendance_states,
        roster,
        can_record,
        can_grant,
        open_credits,
        recovered_by,
        recovers,
    }))
}

/// Chi partecipa all'occorrenza, con l'iscrizione: gli iscritti vivi quel giorno (in ora locale:
/// chi si ritira dal 10 non c'è il 10) e non sospesi; per un recupero, chi ne usa il diritto.
const ENROLLED: &str = "with o as (select offer_id, origin, assignment_id, enrollment_id, (starts_at at time zone 'Europe/Rome')::date as day
                    from occurrence where id = $1),
     enrolled as (
       select e.person_id, e.id as enrollment_id from enrollment e, o
       where o.origin <> 'recovery' and e.offer_id = o.offer_id
         and (o.assignment_id is null or e.id = (select a.enrollment_id from assignment a where a.id = o.assignment_id))
         and (o.enrollment_id is null or e.id = o.enrollment_id)
         -- nelle lezioni collettive non c'è chi ha scelto una formula senza (es. «Solo individuale»)
         and (o.assignment_id is not null or o.enrollment_id is not null
              or not exists (select 1 from enrollment_option x
                             join offer_option_choice ch on ch.tenant_id = x.tenant_id and ch.id = x.offer_option_choice_id
                             where x.enrollment_id = e.id and x.removed_at is null and not ch.in_group_lessons))
         and (e.status in ('active', 'trial', 'suspended')
              or (e.status in ('withdrawn', 'transferred') and e.ended_on > o.day))
         and not exists (select 1 from enrollment_suspension s
                         where s.enrollment_id = e.id and s.starts_on <= o.day
                           and (s.ends_on is null or s.ends_on >= o.day)
                           and (s.resumed_at is null or (s.resumed_at at time zone 'Europe/Rome')::date > o.day))
       union
       select e.person_id, e.id from recovery_credit r join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
       where r.used_by_occurrence_id = $1)";

pub(crate) async fn roster(
    conn: &mut PgConnection,
    occurrence: Uuid,
) -> Result<Vec<RosterEntry>, AppError> {
    Ok(sqlx::query_as(&format!(
        "{ENROLLED},
         who as (select person_id from enrolled union select person_id from attendance where occurrence_id = $1)
         select p.id as person_id, p.first_name, p.last_name, a.status, a.note,
                exists (select 1 from absence_notice n where n.occurrence_id = $1 and n.person_id = p.id) as notified,
                (select r.status from recovery_credit r join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
                 where r.source_occurrence_id = $1 and e.person_id = p.id and r.status <> 'void' limit 1) as recovery,
                {} as document_light
         from who join person p on p.id = who.person_id
         left join attendance a on a.occurrence_id = $1 and a.person_id = p.id
         order by p.last_name, p.first_name",
        crate::documents::light_of("p.id")
    ))
    .bind(occurrence)
    .fetch_all(conn)
    .await?)
}

/// L'iscrizione con cui la persona sta nell'elenco dell'occorrenza.
pub(crate) async fn enrollment_in(
    conn: &mut PgConnection,
    occurrence: Uuid,
    person: Uuid,
) -> Result<Option<Uuid>, AppError> {
    Ok(sqlx::query_scalar(&format!(
        "{ENROLLED} select enrollment_id from enrolled where person_id = $2 limit 1"
    ))
    .bind(occurrence)
    .bind(person)
    .fetch_optional(conn)
    .await?)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AttendanceInput {
    pub person_id: Uuid,
    pub status: String,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ExtraInput {
    /// Inizio, in ora locale.
    pub starts_at: NaiveDateTime,
    pub duration_minutes: i32,
    /// Assente = chi la registra, se insegna.
    pub staff_person_id: Option<Uuid>,
    pub space_id: Option<Uuid>,
    /// L'allievo, per le offerte a lezione individuale (obbligatorio lì).
    pub enrollment_id: Option<Uuid>,
}

/// Può gestire le lezioni fuori calendario di un'offerta: con `occurrence.record`, o se insegna già
/// in quell'offerta (un orario, un'assegnazione o una lezione sua) e la lezione è sua.
async fn may_add(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    offer: Uuid,
    staff: Option<Uuid>,
) -> Result<(), AppError> {
    if has(&mut *conn, current.id, OCCURRENCE_RECORD).await? {
        return Ok(());
    }
    let teaches: bool = sqlx::query_scalar(
        "select exists (select 1 from offer_schedule where offer_id = $1 and staff_person_id = $2)
             or exists (select 1 from offer_teacher where offer_id = $1 and person_id = $2)
             or exists (select 1 from assignment a join enrollment e on e.tenant_id = a.tenant_id and e.id = a.enrollment_id
                        where e.offer_id = $1 and a.staff_person_id = $2)
             or exists (select 1 from occurrence where offer_id = $1 and staff_person_id = $2)",
    )
    .bind(offer)
    .bind(current.person_id)
    .fetch_one(conn)
    .await?;
    if teaches && staff == Some(current.person_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden(OCCURRENCE_RECORD))
    }
}

/// Una lezione fuori calendario: senza orario dell'offerta né assegnazione, per le lezioni
/// estemporanee o per chi non lavora a orari fissi. Occupa insegnante e spazio come le altre.
/// Permesso `occurrence.record`, o l'insegnante che insegna già nell'offerta, per sé.
#[utoipa::path(post, path = "/offers/{id}/occurrences", tag = "register", params(("id" = Uuid, Path)),
    request_body = ExtraInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`occurrence.staff_busy`, `space.busy`")))]
pub async fn add_extra(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(x): Json<ExtraInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if !(5..=600).contains(&x.duration_minutes) {
        return Err(AppError::OccurrenceInvalid(
            "la durata va da 5 a 600 minuti".into(),
        ));
    }
    let mut tx = current.begin(&state.pool).await?;
    let individual: bool = sqlx::query_scalar(
        "select coalesce(t.delivery = 'individual', false) from offer o
         left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id where o.id = $1",
    )
    .bind(offer)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let staff = match x.staff_person_id {
        Some(s) => Some(s),
        None if !has(&mut tx, current.id, OCCURRENCE_RECORD).await? => Some(current.person_id),
        None => None,
    };
    may_add(&mut tx, &current, offer, staff).await?;
    if let Some(e) = x.enrollment_id {
        let ours: bool = sqlx::query_scalar(
            "select exists (select 1 from enrollment where id = $1 and offer_id = $2)",
        )
        .bind(e)
        .bind(offer)
        .fetch_one(&mut *tx)
        .await?;
        if !ours {
            return Err(AppError::OccurrenceInvalid(
                "l'iscrizione non è di questa offerta".into(),
            ));
        }
    } else if individual {
        return Err(AppError::OccurrenceInvalid(
            "per una lezione individuale serve l'allievo".into(),
        ));
    }
    let (id, start, end): (Uuid, DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "insert into occurrence (offer_id, origin, starts_at, ends_at, staff_person_id, space_id, enrollment_id)
         values ($1, 'extra', $2::timestamp at time zone 'Europe/Rome',
                 ($2::timestamp + make_interval(mins => $3)) at time zone 'Europe/Rome', $4, $5, $6)
         returning id, starts_at, ends_at",
    )
    .bind(offer)
    .bind(x.starts_at)
    .bind(x.duration_minutes)
    .bind(staff)
    .bind(x.space_id)
    .bind(x.enrollment_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(staff_busy)?;
    if let Some(space) = x.space_id {
        crate::spaces::occupy(&mut tx, space, start, end, "occurrence", id).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Toglie una lezione fuori calendario ancora da registrare (inserita per sbaglio). Le lezioni
/// del calendario non si tolgono: si registrano come non svolte. Stessi permessi della creazione.
#[utoipa::path(delete, path = "/occurrences/{id}", tag = "register", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid`"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn remove_extra(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let (offer, staff, extra, recorded): (Uuid, Option<Uuid>, bool, bool) = sqlx::query_as(
        "select offer_id, staff_person_id, origin = 'extra',
                recorded_at is not null or exists (select 1 from attendance a where a.occurrence_id = o.id)
         from occurrence o where id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    may_add(&mut tx, &current, offer, staff).await?;
    if !extra || recorded {
        return Err(AppError::OccurrenceInvalid(
            "si tolgono solo le lezioni fuori calendario non ancora registrate".into(),
        ));
    }
    crate::spaces::release(&mut tx, "occurrence", id).await?;
    sqlx::query("delete from occurrence where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Registra un'occorrenza: stato, presenze, contenuti. Uno stato che non conta come svolta libera
/// spazio e insegnante; tornare a uno che conta li riprende, se sono ancora liberi.
#[utoipa::path(put, path = "/occurrences/{id}/record", tag = "register", params(("id" = Uuid, Path)),
    request_body = RecordInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn record(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(r): Json<RecordInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let row: Option<Facts> =
        sqlx::query_as(
            "select offer_id, staff_person_id, space_id, starts_at, ends_at, active from occurrence where id = $1 for update",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let (offer, staff, space, start, end, was_active) = row.ok_or(AppError::NotFound)?;
    if !may_record(&mut tx, &current, staff).await? {
        return Err(AppError::NotFound);
    }
    let (states, attendance_states) = states_of(&mut tx, offer).await?;
    let chosen = states
        .iter()
        .find(|s| s.code == r.state)
        .ok_or_else(|| AppError::OccurrenceInvalid(format!("stato {}", r.state)))?;
    let roster: Vec<Uuid> = roster(&mut tx, id)
        .await?
        .into_iter()
        .map(|p| p.person_id)
        .collect();
    for a in &r.attendances {
        if !attendance_states.iter().any(|s| s.code == a.status) {
            return Err(AppError::OccurrenceInvalid(format!(
                "presenza {}",
                a.status
            )));
        }
        if !roster.contains(&a.person_id) {
            return Err(AppError::OccurrenceInvalid(
                "persona fuori dall'elenco".into(),
            ));
        }
    }
    let content = r
        .content
        .unwrap_or_else(|| Value::Object(Default::default()));
    if !content.is_object() {
        return Err(AppError::OccurrenceInvalid("contenuti".into()));
    }
    let active = chosen.counts_as_held;
    sqlx::query(
        "update occurrence set state = $2, active = $3, content = $4, private_note = $5,
                recorded_at = now(), recorded_by_account_id = $6
         where id = $1",
    )
    .bind(id)
    .bind(&chosen.code)
    .bind(active)
    .bind(&content)
    .bind(
        r.private_note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
    )
    .bind(current.id)
    .execute(&mut *tx)
    .await
    .map_err(staff_busy)?;
    if let Some(space) = space {
        match (was_active, active) {
            (true, false) => crate::spaces::release(&mut tx, "occurrence", id).await?,
            (false, true) => {
                crate::spaces::occupy(&mut tx, space, start, end, "occurrence", id).await?
            }
            _ => {}
        }
    }
    sqlx::query("delete from attendance where occurrence_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for a in &r.attendances {
        sqlx::query("insert into attendance (occurrence_id, person_id, status, note) values ($1, $2, $3, $4)")
            .bind(id)
            .bind(a.person_id)
            .bind(&a.status)
            .bind(a.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
            .execute(&mut *tx)
            .await?;
    }
    // un recupero a ciascuno; cambiando idea i diritti non ancora usati decadono
    if chosen.generates_recovery {
        sqlx::query(&format!(
            "{ENROLLED}
             insert into recovery_credit (enrollment_id, source_occurrence_id, reason)
             select enrollment_id, $1, 'cancelled_by_staff' from enrolled
             on conflict (tenant_id, source_occurrence_id, enrollment_id)
                 do update set status = 'open' where recovery_credit.status = 'void'"
        ))
        .bind(id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "update recovery_credit set status = 'void'
             where source_occurrence_id = $1 and status = 'open' and reason = 'cancelled_by_staff'",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RecoveryInput {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// Predefiniti quelli della lezione da recuperare.
    pub space_id: Option<Uuid>,
    pub staff_person_id: Option<Uuid>,
}

/// Programma il recupero di una lezione: consuma i diritti ancora aperti che quella lezione ha
/// dato, e chi li aveva è l'elenco del recupero. Dall'insegnante o con `occurrence.record`.
#[utoipa::path(post, path = "/occurrences/{id}/recovery", tag = "register", params(("id" = Uuid, Path)),
    request_body = RecoveryInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn recover(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(r): Json<RecoveryInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if r.ends_at <= r.starts_at {
        return Err(AppError::OccurrenceInvalid(
            "la fine viene dopo l'inizio".into(),
        ));
    }
    let mut tx = current.begin(&state.pool).await?;
    let source: Option<Facts> = sqlx::query_as(
        "select offer_id, staff_person_id, space_id, starts_at, ends_at, active from occurrence where id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (offer, staff, space, ..) = source.ok_or(AppError::NotFound)?;
    if !may_record(&mut tx, &current, staff).await? {
        return Err(AppError::NotFound);
    }
    let open: Vec<Uuid> = sqlx::query_scalar(
        "select id from recovery_credit
         where source_occurrence_id = $1 and status = 'open' and (expires_on is null or expires_on >= ($2 at time zone 'Europe/Rome')::date)
         for update",
    )
    .bind(id)
    .bind(r.starts_at)
    .fetch_all(&mut *tx)
    .await?;
    if open.is_empty() {
        return Err(AppError::OccurrenceInvalid(
            "nessun recupero da fare".into(),
        ));
    }
    let (space, staff) = (r.space_id.or(space), r.staff_person_id.or(staff));
    let recovery: Uuid = sqlx::query_scalar(
        "insert into occurrence (offer_id, origin, recovers_occurrence_id, starts_at, ends_at, space_id, staff_person_id)
         values ($1, 'recovery', $2, $3, $4, $5, $6) returning id",
    )
    .bind(offer)
    .bind(id)
    .bind(r.starts_at)
    .bind(r.ends_at)
    .bind(space)
    .bind(staff)
    .fetch_one(&mut *tx)
    .await
    .map_err(staff_busy)?;
    if let Some(space) = space {
        crate::spaces::occupy(
            &mut tx,
            space,
            r.starts_at,
            r.ends_at,
            "occurrence",
            recovery,
        )
        .await?;
    }
    sqlx::query(
        "update recovery_credit set status = 'used', used_by_occurrence_id = $2 where id = any($1)",
    )
    .bind(&open)
    .bind(recovery)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::structure::Saved { id: recovery }),
    ))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct PeriodQuery {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffHours {
    pub staff_person_id: Uuid,
    pub staff_name: String,
    /// Occorrenze registrate con uno stato che conta come svolta.
    pub held: i64,
    pub held_minutes: i64,
    /// Registrate come non svolte (annullate, festività…).
    pub not_held: i64,
    /// Già finite e ancora da registrare.
    pub to_record: i64,
}

/// Ore dello staff in un periodo, dalle occorrenze registrate. Chi ha `person.read` vede tutti,
/// gli altri solo le proprie.
#[utoipa::path(get, path = "/staff-hours", tag = "register", params(PeriodQuery),
    security(("session" = [])), responses((status = 200, body = Vec<StaffHours>)))]
pub async fn staff_hours(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<PeriodQuery>,
) -> Result<Json<Vec<StaffHours>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let all = has(&mut tx, current.id, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select o.staff_person_id, concat_ws(' ', p.first_name, p.last_name) as staff_name,
                count(*) filter (where o.state is not null and o.active) as held,
                coalesce(sum(extract(epoch from o.ends_at - o.starts_at) / 60)
                         filter (where o.state is not null and o.active), 0)::bigint as held_minutes,
                count(*) filter (where o.state is not null and not o.active) as not_held,
                count(*) filter (where o.state is null and o.ends_at < now()) as to_record
         from occurrence o join person p on p.tenant_id = o.tenant_id and p.id = o.staff_person_id
         where o.starts_at >= $1 and o.starts_at < $2 and ($3 or o.staff_person_id = $4)
         group by o.staff_person_id, p.first_name, p.last_name
         order by p.last_name, p.first_name",
    )
    .bind(q.from)
    .bind(q.to)
    .bind(all)
    .bind(current.person_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FamilyLesson {
    pub id: Uuid,
    pub offer_name: String,
    pub origin: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub state_label: Option<String>,
    /// La presenza di questa persona, se registrata.
    pub attendance: Option<String>,
    /// Argomento, compiti, nota per la famiglia (mai la nota privata).
    pub content: Value,
    /// La famiglia ha già avvisato dell'assenza.
    pub notified: bool,
}

/// Le occorrenze di una persona in un periodo, come le vede la famiglia: solo quelle in cui è
/// nell'elenco (iscritta e non sospesa quel giorno, o nel suo recupero).
pub(crate) async fn lessons_of(
    conn: &mut PgConnection,
    locale: &str,
    person: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<FamilyLesson>, AppError> {
    let candidates: Vec<OccurrenceRow> = sqlx::query_as(&format!(
        "{ROWS} where o.starts_at < $3 and o.ends_at > $2
                  and o.offer_id in (select offer_id from enrollment where person_id = $4)
         order by o.starts_at desc"
    ))
    .bind(locale)
    .bind(from)
    .bind(to)
    .bind(person)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = vec![];
    for row in with_labels(candidates) {
        let Some(me) = roster(&mut *conn, row.id)
            .await?
            .into_iter()
            .find(|p| p.person_id == person)
        else {
            continue;
        };
        let (_, attendance_states) = states_of(&mut *conn, row.offer_id).await?;
        let content: Value = sqlx::query_scalar("select content from occurrence where id = $1")
            .bind(row.id)
            .fetch_one(&mut *conn)
            .await?;
        out.push(FamilyLesson {
            id: row.id,
            offer_name: row.offer_name,
            origin: row.origin,
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            state_label: row.state_label,
            attendance: me.status.map(|code| {
                attendance_states
                    .iter()
                    .find(|s| s.code == code)
                    .map_or(code.clone(), |s| s.label.clone())
            }),
            content,
            notified: me.notified,
        });
    }
    Ok(out)
}
