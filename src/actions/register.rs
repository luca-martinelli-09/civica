//! Registro (analisi §5.8, §15.4): i calendari dell'offerta (ricorrenza RFC 5545 in ora locale,
//! con spazio e insegnante) generano le occorrenze; ogni occorrenza occupa lo spazio e
//! l'insegnante. L'insegnante registra stato, presenze e contenuti delle sue occorrenze; la
//! segreteria (permesso `occurrence.record`) di tutte. Gli stati vengono dal tipo di offerta.

use crate::sql::Fetch as _;
use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use laravel::db::{self, col};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offer_types::{AttendanceState, OccurrenceState};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{Assignment, Enrollment, Occurrence};
use crate::permissions::{
    ASSIGNMENT_WRITE, OCCURRENCE_RECORD, OFFER_MANAGE, covers_offer, everywhere, has,
};

const ZONE: &str = "Europe/Rome";

/// La mezzanotte di un giorno in ora italiana, come istante (`::timestamp at time zone`).
pub(crate) fn midnight(day: NaiveDate) -> DateTime<Utc> {
    use chrono::TimeZone as _;
    chrono_tz::Europe::Rome
        .from_local_datetime(&day.and_time(chrono::NaiveTime::MIN))
        .earliest()
        .expect("a Roma l'ora legale cambia alle 2: la mezzanotte c'è sempre")
        .with_timezone(&Utc)
}

/// Una ricorrenza che si calcola in poco tempo. La libreria conta solo le date nell'intervallo
/// chiesto e scarta le altre una a una, senza un tetto: una regola al secondo dal 1900 terrebbe
/// fermo il server. Una lezione si ripete al più ogni giorno, sempre all'ora di `dtstart`.
fn check_rule(dtstart: NaiveDateTime, rule: &str) -> Result<(), AppError> {
    use chrono::Datelike as _;
    let invalid = |why: &str| Err(AppError::OccurrenceInvalid(format!("ricorrenza: {why}")));
    let rule = rule.trim().to_ascii_uppercase();
    if rule.len() > 500 || rule.contains(['\n', '\r']) {
        return invalid("troppo lunga");
    }
    if [
        "HOURLY", "MINUTELY", "SECONDLY", "BYHOUR", "BYMINUTE", "BYSECOND",
    ]
    .iter()
    .any(|w| rule.contains(w))
    {
        return invalid("al massimo una volta al giorno");
    }
    if !(1990..=2200).contains(&dtstart.year()) {
        return invalid("data d'inizio fuori dai limiti");
    }
    Ok(())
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
    check_rule(dtstart, rule)?;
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OccurrenceRow {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub origin: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub starts_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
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
pub(crate) fn with_labels(rows: Vec<OccurrenceRow>) -> Vec<OccurrenceRow> {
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

pub(crate) const ROWS: &str = "select o.id, o.offer_id, coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name, o.origin,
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
                  and ((o.starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date = (now() at time zone 'Europe/Rome')::date
         order by o.starts_at"
    ))
    .bind(locale)
    .bind(person).all()
    .await?;
    Ok(with_labels(rows))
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
    /// Presenza segnata dal portale col QR, che l'insegnante non ha ancora confermato.
    pub checked_in: bool,
    /// Il diritto al recupero che questa lezione ha dato alla persona: `open`, `used`, `expired`.
    pub recovery: Option<String>,
    /// Semaforo dei documenti a scadenza: `expired`, `expiring`, `ok`.
    pub document_light: Option<String>,
}

/// L'offerta col suo tipo, se ce l'ha (`o` e `t`).
pub(crate) fn with_type(offer: Uuid) -> db::Builder {
    db::table("offer as o")
        .left_join("offer_type as t", col("t.id").eq(col("o.offer_type_id")))
        .filter(col("o.id").eq(offer))
}

/// Stati del registro e delle presenze dell'offerta: quelli del tipo, o i predefiniti.
pub(crate) async fn states_of(
    offer: Uuid,
) -> Result<(Vec<OccurrenceState>, Vec<AttendanceState>), AppError> {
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

/// Le condizioni per cui l'iscrizione `e` è nell'elenco dell'occorrenza `o` (con `o.day`, il suo
/// giorno in ora locale): `$2` sono gli stati di chi frequenta (`Enrollment::ATTENDING`). In una
/// macro perché `ENROLLED` e il conteggio delle lezioni della scheda (`person_summaries`) la
/// compongano con `concat!`.
macro_rules! enrolled_in {
    () => {
        "o.origin <> 'recovery' and e.offer_id = o.offer_id
         and (o.assignment_id is null or e.id = (select a.enrollment_id from assignment a where a.id = o.assignment_id))
         and (o.enrollment_id is null or e.id = o.enrollment_id)
         -- nelle lezioni collettive non c'è chi ha scelto una formula senza (es. «Solo individuale»)
         and (o.assignment_id is not null or o.enrollment_id is not null
              or not exists (select 1 from enrollment_option x
                             join offer_option_choice ch on ch.tenant_id = x.tenant_id and ch.id = x.offer_option_choice_id
                             where x.enrollment_id = e.id and x.removed_at is null and not ch.in_group_lessons))
         and (e.status = any($2)
              or (e.status in ('withdrawn', 'transferred') and e.ended_on > o.day)
              -- la conclusione vale fino all'ultimo giorno dell'offerta compreso
              or (e.status = 'completed' and e.ended_on >= o.day))
         and not exists (select 1 from enrollment_suspension s
                         where s.enrollment_id = e.id and s.starts_on <= o.day
                           and (s.ends_on is null or s.ends_on >= o.day)
                           and (s.resumed_at is null or ((s.resumed_at at time zone 'UTC') at time zone 'Europe/Rome')::date > o.day))"
    };
}
pub(crate) use enrolled_in;

/// Chi partecipa all'occorrenza, con l'iscrizione: gli iscritti vivi quel giorno (in ora locale:
/// chi si ritira dal 10 non c'è il 10) e non sospesi; per un recupero, chi ne usa il diritto.
/// `$1` è l'occorrenza, `$2` gli stati di chi frequenta (`Enrollment::ATTENDING`).
pub(crate) const ENROLLED: &str = concat!(
    "with o as (select offer_id, origin, assignment_id, enrollment_id, ((starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date as day
                    from occurrence where id = $1),
     enrolled as (
       select e.person_id, e.id as enrollment_id from enrollment e, o
       where ",
    enrolled_in!(),
    "
       union
       select e.person_id, e.id from recovery_credit r join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
       where r.used_by_occurrence_id = $1)"
);

pub(crate) async fn roster(occurrence: Uuid) -> Result<Vec<RosterEntry>, AppError> {
    // SQL: CTE (`ENROLLED`), `union` e il semaforo dei documenti
    Ok(crate::sql::query_built(&format!(
        "{ENROLLED},
         who as (select person_id from enrolled union select person_id from attendance where occurrence_id = $1)
         select p.id as person_id, p.first_name, p.last_name, a.status, a.note,
                exists (select 1 from absence_notice n where n.occurrence_id = $1 and n.person_id = p.id) as notified,
                a.checked_in_at is not null as checked_in,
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

/// Come una persona sta in un'occorrenza.
#[derive(sqlx::FromRow)]
struct Place {
    occurrence_id: Uuid,
    /// Le iscrizioni con cui è nell'elenco.
    enrollments: Vec<Uuid>,
    /// Ha una presenza registrata, con lo stato se c'è.
    marked: bool,
    status: Option<String>,
    notified: bool,
    content: Value,
}

/// `roster` ed `enrollment_in` di una persona su più occorrenze, con una query sola.
async fn places_in(occurrences: Vec<Uuid>, person: Uuid) -> Result<HashMap<Uuid, Place>, AppError> {
    const PLACES: &str = concat!(
        "select o.id as occurrence_id,
                array(select e.id from enrollment e where e.person_id = $3 and ",
        enrolled_in!(),
        "
                      union
                      select e.id from recovery_credit r join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
                      where r.used_by_occurrence_id = o.id and e.person_id = $3) as enrollments,
                a.person_id is not null as marked, a.status,
                exists (select 1 from absence_notice n where n.occurrence_id = o.id and n.person_id = $3) as notified,
                coalesce(o.content, 'null') as content
         from (select id, offer_id, origin, assignment_id, enrollment_id, content,
                      ((starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date as day
               from occurrence where id = any($1)) o
         left join attendance a on a.occurrence_id = o.id and a.person_id = $3"
    );
    // SQL: le condizioni dell'elenco (`enrolled_in!`) correlate a ogni occorrenza
    let rows: Vec<Place> = crate::sql::query(PLACES)
        .bind(occurrences)
        .bind(Enrollment::ATTENDING.to_vec())
        .bind(person)
        .all()
        .await?;
    Ok(rows.into_iter().map(|p| (p.occurrence_id, p)).collect())
}

/// Può gestire le lezioni fuori calendario di un'offerta: con `occurrence.record`, o se insegna già
/// in quell'offerta (un orario, un'assegnazione in corso o, senza assegnazioni, una lezione recente) e la lezione è sua.
pub(crate) async fn may_add(
    current: &CurrentAccount,
    offer: Uuid,
    staff: Option<Uuid>,
) -> Result<(), AppError> {
    if covers_offer(current.id, &[OCCURRENCE_RECORD], offer).await? {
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
            .filter(db::raw!("assignment.valid_to is null or assignment.valid_to >= (now() at time zone 'Europe/Rome')::date"))
            .exists()
            .await?
        || Occurrence::query()
            .filter(Occurrence::offer_id.eq(offer) & Occurrence::staff_person_id.eq(me))
            // chi registra le lezioni quando capitano non ha orari né assegnazioni: valgono le sue
            // lezioni recenti, finché la segreteria non chiude un'assegnazione
            .filter(db::raw!(
                "ends_at >= (now() at time zone 'utc') - interval '60 days'
                 and not exists (select 1 from assignment a join enrollment e on e.id = a.enrollment_id
                                 where e.offer_id = occurrence.offer_id and a.staff_person_id = occurrence.staff_person_id)"
            ))
            .exists()
            .await?;
    if teaches && staff == Some(current.person_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden(OCCURRENCE_RECORD))
    }
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PeriodQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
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
    let mut places = places_in(candidates.iter().map(|o| o.id).collect(), person).await?;
    let mut states: HashMap<Uuid, Vec<AttendanceState>> = HashMap::new();
    let mut out = vec![];
    for row in with_labels(candidates) {
        let Some(me) = places
            .remove(&row.id)
            .filter(|p| p.marked || !p.enrollments.is_empty())
        else {
            continue;
        };
        if let std::collections::hash_map::Entry::Vacant(e) = states.entry(row.offer_id) {
            e.insert(states_of(row.offer_id).await?.1);
        }
        let attendance_states = &states[&row.offer_id];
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
            content: me.content,
            notified: me.notified,
        });
    }
    Ok(out)
}

/// Genera in `[from, to)` le occorrenze dei calendari dell'offerta, o di uno solo. Quelle che ci
/// sono già restano; quelle con spazio o insegnante occupati si saltano e si elencano.
pub(crate) async fn generate(
    offer: Uuid,
    only: Option<Uuid>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Generated, AppError> {
    let plans = crate::actions::data::offer_occurrences::plans(offer).await?;
    let mut out = Generated {
        created: 0,
        skipped: vec![],
    };
    for (schedule, dtstart, minutes, rule, space, staff) in plans {
        if only.is_some_and(|only| only != schedule) {
            continue;
        }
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
    Ok(out)
}

/// `offer.manage`, `assignment.write` su tutto l'ente, o l'insegnante del corso che lavora per sé (orari, lezioni dal calendario).
pub(crate) async fn require_course(
    current: &CurrentAccount,
    offer: Uuid,
    staff: Option<Uuid>,
) -> Result<(), AppError> {
    if has(current.id, OFFER_MANAGE).await? || everywhere(current.id, ASSIGNMENT_WRITE).await? {
        return Ok(());
    }
    let teaches = db::table("offer_teacher")
        .filter(col("offer_id").eq(offer) & col("person_id").eq(current.person_id))
        .exists()
        .await?;
    if teaches && staff == Some(current.person_id) {
        Ok(())
    } else {
        Err(AppError::Forbidden(OFFER_MANAGE))
    }
}

/// Le lezioni di un'iscrizione: quelle in cui la persona è nell'elenco con questa iscrizione
/// (come nel registro: viva e non sospesa quel giorno, o nel suo recupero) e quelle dell'offerta
/// in cui ha già una presenza. Dalla più vecchia.
pub(crate) async fn lessons_of_enrollment(
    locale: &str,
    enrollment: &Enrollment,
) -> Result<Vec<OccurrenceRow>, AppError> {
    // SQL: le righe del registro (`ROWS`) dell'offerta e dei recuperi usati dall'iscrizione
    let candidates: Vec<OccurrenceRow> = crate::sql::query_built(&format!(
        "{ROWS} where o.offer_id = $2
                  or o.id in (select used_by_occurrence_id from recovery_credit where enrollment_id = $3)
         order by o.starts_at, o.id"
    ))
    .bind(locale)
    .bind(enrollment.offer_id)
    .bind(enrollment.id)
    .all()
    .await?;
    let places = places_in(
        candidates.iter().map(|o| o.id).collect(),
        enrollment.person_id,
    )
    .await?;
    Ok(with_labels(candidates)
        .into_iter()
        .filter(|row| {
            places.get(&row.id).is_some_and(|p| {
                (row.offer_id == enrollment.offer_id && p.marked)
                    || p.enrollments.contains(&enrollment.id)
            })
        })
        .collect())
}

/// La presenza di una persona a una lezione già passata, dalla sua iscrizione: con gli stessi
/// permessi e controlli della registrazione. `None` toglie la presenza. Una lezione ancora da
/// registrare diventa svolta (il primo stato che conta come svolta); in una non svolta la presenza
/// non si segna, come nel registro.
pub(crate) async fn mark(
    current: &CurrentAccount,
    enrollment: &Enrollment,
    occurrence: Uuid,
    status: Option<&str>,
    note: Option<&str>,
) -> laravel::Result<()> {
    use laravel::prelude::Authorizable as _;
    let mut o = Occurrence::query()
        .filter(Occurrence::id.eq(occurrence))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    current
        .authorize(crate::models::OccurrencePolicy::record, &o)
        .await?;
    let person = enrollment.person_id;
    let marked = db::table("attendance")
        .filter(col("occurrence_id").eq(occurrence) & col("person_id").eq(person))
        .exists()
        .await?;
    let mine = (o.offer_id == enrollment.offer_id && marked)
        || enrollment_in(occurrence, person).await? == Some(enrollment.id);
    if !mine {
        return Err(AppError::OccurrenceInvalid("lezione di un'altra iscrizione".into()).into());
    }
    if crate::support::time::to_utc(o.starts_at) > crate::support::time::now_utc() {
        return Err(AppError::OccurrenceInvalid("la lezione non è ancora iniziata".into()).into());
    }
    let (states, attendance_states) = states_of(o.offer_id).await?;
    let Some(status) = status else {
        db::table("attendance")
            .filter(col("occurrence_id").eq(occurrence) & col("person_id").eq(person))
            .delete()
            .await?;
        return Ok(());
    };
    let Some(chosen) = attendance_states.iter().find(|s| s.code == status) else {
        return Err(AppError::OccurrenceInvalid(format!("presenza {status}")).into());
    };
    crate::actions::checks::enforce_attendance(person, chosen.counts_as_present).await?;
    match &o.state {
        Some(code) if !states.iter().any(|s| &s.code == code && s.counts_as_held) => {
            return Err(AppError::OccurrenceInvalid("la lezione non è stata svolta".into()).into());
        }
        Some(_) => {}
        None => {
            let held = states.iter().find(|s| s.counts_as_held).ok_or_else(|| {
                AppError::OccurrenceInvalid("nessuno stato di lezione svolta".into())
            })?;
            laravel::model::update!(o {
                state: &held.code,
                recorded_at: laravel::now(),
                recorded_by_account_id: current.id,
            })
            .await
            .map_err(staff_busy)?;
        }
    }
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    // SQL: upsert sulla chiave (ente, lezione, persona)
    crate::sql::query(
        "insert into attendance (occurrence_id, person_id, status, note) values ($1, $2, $3, $4)
         on conflict (tenant_id, occurrence_id, person_id)
             do update set status = excluded.status, note = excluded.note, checked_in_at = null",
    )
    .bind(occurrence)
    .bind(person)
    .bind(status)
    .bind(note)
    .exec()
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ricorrenze_senza_fine_rifiutate() {
        let day = |y| {
            chrono::NaiveDate::from_ymd_opt(y, 1, 5)
                .unwrap()
                .and_hms_opt(17, 0, 0)
                .unwrap()
        };
        let from = day(2026).and_utc();
        let run = |y, rule: &str| starts(day(y), Some(rule), from, from + chrono::Days::new(14));
        assert_eq!(run(2026, "FREQ=WEEKLY;BYDAY=MO").unwrap().len(), 2);
        for rule in [
            "FREQ=SECONDLY",
            "freq=minutely",
            "FREQ=DAILY;BYHOUR=1,2;BYSECOND=1,2,3",
            "FREQ=DAILY\nEXRULE:FREQ=DAILY",
        ] {
            assert!(run(2026, rule).is_err(), "{rule}");
        }
        assert!(run(1000, "FREQ=DAILY").is_err());
    }
}
