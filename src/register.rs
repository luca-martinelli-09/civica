//! Registro (analisi §5.8, §15.4): i calendari dell'offerta (ricorrenza RFC 5545 in ora locale,
//! con spazio e insegnante) generano le occorrenze; ogni occorrenza occupa lo spazio e
//! l'insegnante. L'insegnante registra stato, presenze e contenuti delle sue occorrenze; la
//! segreteria (permesso `occurrence.record`) di tutte. Gli stati vengono dal tipo di offerta.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, Utc};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offer_types::{AttendanceState, OccurrenceState};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{
    Assignment, Enrollment, Occurrence, OccurrencePolicy, Offer, OfferPolicy, RecoveryCredit,
};
use crate::permissions::{OCCURRENCE_RECORD, PERSON_READ, has};
use crate::support::time::{from_utc, to_naive, to_utc};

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

/// La mezzanotte di un giorno in ora italiana, come istante (`::timestamp at time zone`).
pub(crate) fn midnight(day: NaiveDate) -> DateTime<Utc> {
    use chrono::TimeZone as _;
    chrono_tz::Europe::Rome
        .from_local_datetime(&day.and_time(chrono::NaiveTime::MIN))
        .earliest()
        .expect("a Roma l'ora legale cambia alle 2: la mezzanotte c'è sempre")
        .with_timezone(&Utc)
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
#[utoipa::path(get, path = "/offers/{offer}/schedules", tag = "register", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Schedule>)))]
pub async fn schedules(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Schedule>>, AppError> {
    current.authorize(OfferPolicy::view_any, ()).await?;
    // SQL: la durata è un `interval` e l'inizio un `timestamp` del contratto (chrono)
    let rows = crate::sql::query_built(&format!(
        "{SCHEDULES} where c.offer_id = $1 order by c.dtstart"
    ))
    .bind(offer)
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Aggiunge un calendario all'offerta. Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers/{offer}/schedules", tag = "register", params(("offer" = Uuid, Path)),
    request_body = ScheduleInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)")))]
pub async fn add_schedule(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(c): Json<ScheduleInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    if c.duration_minutes <= 0 {
        return Err(AppError::OccurrenceInvalid("durata".into()));
    }
    // la regola si prova subito, così un errore non arriva alla generazione
    starts(c.dtstart, c.rrule.as_deref(), Utc::now(), Utc::now())?;
    crate::teaching::require_course(&current, offer, c.staff_person_id).await?;
    // SQL: la durata è un `interval`, che i modelli e il query builder non scrivono
    let id: Uuid = crate::sql::query(
        "insert into offer_schedule (offer_id, dtstart, duration, rrule, space_id, staff_person_id)
         values ($1, $2, make_interval(mins => $3), $4, $5, $6) returning id",
    )
    .bind(offer)
    .bind(c.dtstart)
    .bind(c.duration_minutes)
    .bind(c.rrule.as_deref().map(str::trim).filter(|r| !r.is_empty()))
    .bind(c.space_id)
    .bind(c.staff_person_id)
    .scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Toglie un calendario con le sue occorrenze future non registrate; quelle passate restano.
/// Permesso `offer.manage`.
#[utoipa::path(delete, path = "/offer-schedules/{offer_schedule}", tag = "register", params(("offer_schedule" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove_schedule(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    current.authorize(OfferPolicy::manage, ()).await?;
    // SQL: `delete … returning`, le lezioni tolte liberano poi il loro spazio
    let future: Vec<Uuid> = crate::sql::query(
        "delete from occurrence where schedule_id = $1 and starts_at > now() and state is null returning id",
    )
    .bind(id).scalar_all()
    .await?;
    for o in future {
        crate::actions::spaces::release("occurrence", o).await?;
    }
    let done = db::table("offer_schedule")
        .filter(col("id").eq(id))
        .delete()
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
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
#[utoipa::path(post, path = "/offers/{offer}/occurrences/generate", tag = "register",
    params(("offer" = Uuid, Path)), request_body = GenerateInput, security(("session" = [])),
    responses((status = 200, body = Generated), (status = 404, body = ErrorBody)))]
pub async fn generate(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(g): Json<GenerateInput>,
) -> Result<Json<Generated>, AppError> {
    crate::teaching::require_course(&current, offer, Some(current.person_id)).await?;
    let o = Offer::find(offer).await?.ok_or(AppError::NotFound)?;
    let today = crate::tenancy::today().await?;
    let last = o.ends_on.map_or(today + Days::new(90), to_naive);
    let from = midnight(o.starts_on.map_or(today, to_naive));
    let to = midnight(g.until.map_or(last, |until| last.min(until)) + Days::new(1));
    // SQL: la durata è un `interval`
    let plans: Vec<Plan> =
        crate::sql::query(
            "select id, dtstart, (extract(epoch from duration) / 60)::int, rrule, space_id, staff_person_id
             from offer_schedule where offer_id = $1",
        )
        .bind(offer).all()
        .await?;
    let mut out = Generated {
        created: 0,
        skipped: vec![],
    };
    for (schedule, dtstart, minutes, rule, space, staff) in plans {
        for start in starts(dtstart, rule.as_deref(), from, to)? {
            let end = start + chrono::Duration::minutes(minutes.into());
            // ogni occorrenza nel suo savepoint: una occupata non ferma le altre
            let made = crate::sql::savepoint(async || {
                place(offer, Source::Schedule(schedule), start, end, space, staff).await
            })
            .await;
            match made {
                Ok(true) => out.created += 1,
                Ok(false) => {}
                Err(e @ (AppError::SpaceBusy | AppError::StaffBusy)) => {
                    out.skipped.push(Skipped {
                        starts_at: start,
                        reason: e.code().into(),
                    });
                }
                Err(e) => return Err(e),
            }
        }
    }
    crate::actions::holidays::apply(Some(offer)).await?;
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
    // SQL: `on conflict … do nothing returning id`, atomico se due generano insieme
    let id: Option<Uuid> = crate::sql::query_built(&format!(
        "insert into occurrence (offer_id, {column}, starts_at, ends_at, space_id, staff_person_id)
         values ($1, $2, $3, $4, $5, $6) on conflict (tenant_id, {column}, starts_at) do nothing returning id"
    ))
    .bind(offer)
    .bind(from)
    .bind(start)
    .bind(end)
    .bind(space)
    .bind(staff).scalar_optional()
    .await
    .map_err(staff_busy)?;
    let Some(id) = id else { return Ok(false) };
    if let Some(space) = space {
        crate::actions::spaces::occupy(space, start, end, "occurrence", id).await?;
    }
    Ok(true)
}

pub(crate) fn staff_busy(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.code().as_deref() == Some("23P01") => AppError::StaffBusy,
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
    let defaults = crate::actions::offer_types::default_occurrence();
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
pub(crate) async fn today_for(locale: &str, person: Uuid) -> laravel::Result<Vec<OccurrenceRow>> {
    // SQL: le righe del registro (`ROWS`) con sottoquery e nomi, e il contratto in chrono
    let rows = crate::sql::query_built(&format!(
        "{ROWS} where o.staff_person_id = $2 and o.active
                  and (o.starts_at at time zone 'Europe/Rome')::date = (now() at time zone 'Europe/Rome')::date
         order by o.starts_at"
    ))
    .bind(locale)
    .bind(person).all()
    .await?;
    Ok(with_labels(rows))
}

/// Occorrenze di un periodo: chi ha `person.read` le vede tutte, gli altri solo le proprie
/// come insegnante.
#[utoipa::path(get, path = "/occurrences", tag = "register", params(ListQuery),
    security(("session" = [])), responses((status = 200, body = Vec<OccurrenceRow>)))]
pub async fn list(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<OccurrenceRow>>, AppError> {
    let all = has(current.id, PERSON_READ).await?;
    // SQL: le righe del registro (`ROWS`), come sopra
    let rows = crate::sql::query_built(&format!(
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
    .bind(all).all()
    .await?;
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

/// L'offerta col suo tipo, se ce l'ha (`o` e `t`).
pub(crate) fn with_type(offer: Uuid) -> db::Builder {
    db::table("offer as o")
        .left_join("offer_type as t", col("t.id").eq(col("o.offer_type_id")))
        .filter(col("o.id").eq(offer))
}

/// Stati del registro e delle presenze dell'offerta: quelli del tipo, o i predefiniti.
async fn states_of(offer: Uuid) -> Result<(Vec<OccurrenceState>, Vec<AttendanceState>), AppError> {
    let (occ, att): (Option<Value>, Option<Value>) = with_type(offer)
        .select(["t.occurrence_states", "t.attendance_states"])
        .first()
        .await?
        .unwrap_or((None, None));
    let occ = occ
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_else(crate::actions::offer_types::default_occurrence);
    let att = att
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_else(crate::actions::offer_types::default_attendance);
    Ok((occ, att))
}

/// Un'occorrenza con chi partecipa e le presenze. L'insegnante vede le sue; chi ha `person.read`
/// tutte.
#[utoipa::path(get, path = "/occurrences/{occurrence}", tag = "register", params(("occurrence" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = OccurrenceDetail), (status = 404, body = ErrorBody)))]
pub async fn detail(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<OccurrenceDetail>, AppError> {
    let o = Occurrence::find_or_fail(id).await?;
    current.authorize(OccurrencePolicy::view, &o).await?;
    let can_record = OccurrencePolicy::records(&current, &o).await?;
    // SQL: le righe del registro (`ROWS`)
    let occurrence: OccurrenceRow = crate::sql::query_built(&format!("{ROWS} where o.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .one()
        .await?;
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

/// Chi partecipa all'occorrenza, con l'iscrizione: gli iscritti vivi quel giorno (in ora locale:
/// chi si ritira dal 10 non c'è il 10) e non sospesi; per un recupero, chi ne usa il diritto.
/// `$1` è l'occorrenza, `$2` gli stati di chi frequenta (`Enrollment::ATTENDING`).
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
         and (e.status = any($2)
              or (e.status in ('withdrawn', 'transferred') and e.ended_on > o.day))
         and not exists (select 1 from enrollment_suspension s
                         where s.enrollment_id = e.id and s.starts_on <= o.day
                           and (s.ends_on is null or s.ends_on >= o.day)
                           and (s.resumed_at is null or (s.resumed_at at time zone 'Europe/Rome')::date > o.day))
       union
       select e.person_id, e.id from recovery_credit r join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
       where r.used_by_occurrence_id = $1)";

pub(crate) async fn roster(occurrence: Uuid) -> Result<Vec<RosterEntry>, AppError> {
    // SQL: CTE (`ENROLLED`), `union` e il semaforo dei documenti
    Ok(crate::sql::query_built(&format!(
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
        crate::actions::documents::light_of("p.id")
    ))
    .bind(occurrence)
    .bind(Enrollment::ATTENDING.to_vec())
    .all()
    .await?)
}

/// L'iscrizione con cui la persona sta nell'elenco dell'occorrenza.
pub(crate) async fn enrollment_in(
    occurrence: Uuid,
    person: Uuid,
) -> Result<Option<Uuid>, AppError> {
    // SQL: CTE (`ENROLLED`)
    Ok(crate::sql::query_built(&format!(
        "{ENROLLED} select enrollment_id from enrolled where person_id = $3 limit 1"
    ))
    .bind(occurrence)
    .bind(Enrollment::ATTENDING.to_vec())
    .bind(person)
    .scalar_optional()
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
    current: &CurrentAccount,
    offer: Uuid,
    staff: Option<Uuid>,
) -> Result<(), AppError> {
    if has(current.id, OCCURRENCE_RECORD).await? {
        return Ok(());
    }
    let me = current.person_id;
    let teaches = db::table("offer_schedule")
        .filter(col("offer_id").eq(offer) & col("staff_person_id").eq(me))
        .exists()
        .await?
        || db::table("offer_teacher")
            .filter(col("offer_id").eq(offer) & col("person_id").eq(me))
            .exists()
            .await?
        || Assignment::query()
            .join("enrollment", Enrollment::id.eq(Assignment::enrollment_id))
            .filter(Enrollment::offer_id.eq(offer) & Assignment::staff_person_id.eq(me))
            .exists()
            .await?
        || Occurrence::query()
            .filter(Occurrence::offer_id.eq(offer) & Occurrence::staff_person_id.eq(me))
            .exists()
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
#[utoipa::path(post, path = "/offers/{offer}/occurrences", tag = "register", params(("offer" = Uuid, Path)),
    request_body = ExtraInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`occurrence.staff_busy`, `space.busy`")))]
pub async fn add_extra(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(x): Json<ExtraInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    if !(5..=600).contains(&x.duration_minutes) {
        return Err(AppError::OccurrenceInvalid(
            "la durata va da 5 a 600 minuti".into(),
        ));
    }
    let delivery: Option<String> = with_type(offer)
        .select(["t.delivery"])
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let individual = delivery.as_deref() == Some("individual");
    let staff = match x.staff_person_id {
        Some(s) => Some(s),
        None if !has(current.id, OCCURRENCE_RECORD).await? => Some(current.person_id),
        None => None,
    };
    may_add(&current, offer, staff).await?;
    if let Some(e) = x.enrollment_id {
        let ours = Enrollment::query()
            .filter(Enrollment::id.eq(e) & Enrollment::offer_id.eq(offer))
            .exists()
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
    // SQL: inizio e fine dall'ora locale con `at time zone` del database, anche la notte del cambio d'ora
    let (id, start, end): (Uuid, DateTime<Utc>, DateTime<Utc>) = crate::sql::query(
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
    .bind(x.enrollment_id).one()
    .await
    .map_err(staff_busy)?;
    if let Some(space) = x.space_id {
        crate::actions::spaces::occupy(space, start, end, "occurrence", id).await?;
    }
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Toglie una lezione fuori calendario ancora da registrare (inserita per sbaglio). Le lezioni
/// del calendario non si tolgono: si registrano come non svolte. Stessi permessi della creazione.
#[utoipa::path(delete, path = "/occurrences/{occurrence}", tag = "register", params(("occurrence" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid`"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn remove_extra(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let o = Occurrence::find(id).await?.ok_or(AppError::NotFound)?;
    may_add(&current, o.offer_id, o.staff_person_id).await?;
    let recorded = o.recorded_at.is_some()
        || db::table("attendance")
            .filter(col("occurrence_id").eq(id))
            .exists()
            .await?;
    if o.origin != "extra" || recorded {
        return Err(AppError::OccurrenceInvalid(
            "si tolgono solo le lezioni fuori calendario non ancora registrate".into(),
        ));
    }
    crate::actions::spaces::release("occurrence", id).await?;
    o.delete().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Registra un'occorrenza: stato, presenze, contenuti. Uno stato che non conta come svolta libera
/// spazio e insegnante; tornare a uno che conta li riprende, se sono ancora liberi.
#[utoipa::path(put, path = "/occurrences/{occurrence}/record", tag = "register", params(("occurrence" = Uuid, Path)),
    request_body = RecordInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn record(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(r): Json<RecordInput>,
) -> Result<StatusCode, AppError> {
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
    db::table("attendance")
        .filter(col("occurrence_id").eq(id))
        .delete()
        .await?;
    for a in &r.attendances {
        db::table("attendance")
            .insert(values! {
                occurrence_id: id,
                person_id: a.person_id,
                status: &a.status,
                note: a.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
            })
            .await?;
    }
    // un recupero a ciascuno; cambiando idea i diritti non ancora usati decadono
    if chosen.generates_recovery {
        // SQL: CTE (`ENROLLED`) e upsert con una `where` (torna aperto solo un diritto annullato)
        crate::sql::query_built(&format!(
            "{ENROLLED}
             insert into recovery_credit (enrollment_id, source_occurrence_id, reason)
             select enrollment_id, $1, 'cancelled_by_staff' from enrolled
             on conflict (tenant_id, source_occurrence_id, enrollment_id)
                 do update set status = 'open' where recovery_credit.status = 'void'"
        ))
        .bind(id)
        .bind(Enrollment::ATTENDING.to_vec())
        .exec()
        .await?;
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
#[utoipa::path(post, path = "/occurrences/{occurrence}/recovery", tag = "register", params(("occurrence" = Uuid, Path)),
    request_body = RecoveryInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn recover(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(r): Json<RecoveryInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    if r.ends_at <= r.starts_at {
        return Err(AppError::OccurrenceInvalid(
            "la fine viene dopo l'inizio".into(),
        ));
    }
    let source = Occurrence::find(id).await?.ok_or(AppError::NotFound)?;
    current.authorize(OccurrencePolicy::record, &source).await?;
    // i diritti ancora validi il giorno del recupero, bloccati finché non sono usati
    let day = crate::support::time::from_naive(crate::booking_flow::day_of(r.starts_at));
    let open = RecoveryCredit::query()
        .filter(RecoveryCredit::source_occurrence_id.eq(id) & RecoveryCredit::status.eq("open"))
        .filter(RecoveryCredit::expires_on.is_null() | RecoveryCredit::expires_on.ge(day))
        .lock_for_update()
        .pluck(RecoveryCredit::id)
        .await?;
    if open.is_empty() {
        return Err(AppError::OccurrenceInvalid(
            "nessun recupero da fare".into(),
        ));
    }
    let space = r.space_id.or(source.space_id);
    let recovery = create!(Occurrence {
        offer_id: source.offer_id,
        origin: "recovery",
        recovers_occurrence_id: id,
        starts_at: from_utc(r.starts_at),
        ends_at: from_utc(r.ends_at),
        space_id: space,
        staff_person_id: r.staff_person_id.or(source.staff_person_id),
    })
    .await
    .map_err(staff_busy)?
    .id;
    if let Some(space) = space {
        crate::actions::spaces::occupy(space, r.starts_at, r.ends_at, "occurrence", recovery)
            .await?;
    }
    update!(RecoveryCredit::query().filter(RecoveryCredit::id.is_in(open)) {
        status: "used",
        used_by_occurrence_id: recovery,
    })
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: recovery }),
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
    current: CurrentAccount,
    Query(q): Query<PeriodQuery>,
) -> Result<Json<Vec<StaffHours>>, AppError> {
    let all = has(current.id, PERSON_READ).await?;
    // SQL: aggregati con `filter` e minuti da un intervallo
    let rows = crate::sql::query(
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
    .bind(current.person_id).all()
    .await?;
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
    locale: &str,
    person: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<FamilyLesson>, AppError> {
    // SQL: le righe del registro (`ROWS`)
    let candidates: Vec<OccurrenceRow> = crate::sql::query_built(&format!(
        "{ROWS} where o.starts_at < $3 and o.ends_at > $2
                  and o.offer_id in (select offer_id from enrollment where person_id = $4)
         order by o.starts_at desc"
    ))
    .bind(locale)
    .bind(from)
    .bind(to)
    .bind(person)
    .all()
    .await?;
    let mut out = vec![];
    for row in with_labels(candidates) {
        let Some(me) = roster(row.id)
            .await?
            .into_iter()
            .find(|p| p.person_id == person)
        else {
            continue;
        };
        let (_, attendance_states) = states_of(row.offer_id).await?;
        let content = Occurrence::query()
            .filter(Occurrence::id.eq(row.id))
            .value(Occurrence::content)
            .await?
            .unwrap_or_default();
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
