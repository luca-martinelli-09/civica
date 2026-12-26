//! Recuperi per assenza (analisi §15.4.1): di norma un'assenza non si recupera. Se la regola del
//! registro lo prevede, l'assenza avvisata dal portale con il preavviso giusto dà un diritto al
//! recupero, fino a un massimo per periodo e con scadenza a fine periodo; il maestro con
//! `recovery.grant` lo concede anche fuori da queste condizioni. I diritti scaduti decadono.

use crate::sql::Fetch as _;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use laravel::db::{self, col, values};
use laravel::model::update;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offer_types::OccurrencePolicy;
use crate::error::AppError;
use crate::levels::{self, Level, Origin};
use crate::models::{Occurrence, RecoveryCredit};
use crate::support::time::{from_naive, to_utc};

/// La regola del registro dell'offerta: quella dell'offerta, del tipo, o la predefinita.
pub(crate) async fn policy_of(offer: Uuid) -> Result<OccurrencePolicy, AppError> {
    let (own, of_type): (Option<Value>, Option<Value>) = crate::actions::register::with_type(offer)
        .select(["o.occurrence_policy", "t.occurrence_policy"])
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let at = |level| Origin {
        level,
        id: None,
        name: String::new(),
    };
    let value = levels::resolve([(at(Level::OfferType), of_type), (at(Level::Offer), own)]).value;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Primo giorno e ultimo giorno del periodo che contiene il giorno (4 mesi = quadrimestri).
pub(crate) fn period(day: NaiveDate, months: i32) -> (NaiveDate, NaiveDate) {
    let months = months.clamp(1, 12) as u32;
    let first = (day.month0() / months) * months;
    let start = NaiveDate::from_ymd_opt(day.year(), first + 1, 1).expect("data");
    let end = start
        .checked_add_months(chrono::Months::new(months))
        .expect("data")
        - Duration::days(1);
    (start, end)
}

/// Lezione, iscrizione della persona in quella lezione e giorno locale.
pub(crate) async fn facts(
    occurrence: Uuid,
    person: Uuid,
) -> Result<(Uuid, Uuid, DateTime<Utc>, NaiveDate), AppError> {
    let enrollment = crate::actions::register::enrollment_in(occurrence, person)
        .await?
        .ok_or_else(|| AppError::OccurrenceInvalid("persona fuori dall'elenco".into()))?;
    let lesson = Occurrence::find_or_fail(occurrence).await?;
    let starts_at = to_utc(lesson.starts_at);
    Ok((
        lesson.offer_id,
        enrollment,
        starts_at,
        crate::booking_flow::day_of(starts_at),
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AbsenceInput {
    pub occurrence_id: Uuid,
    #[validate(max_length(1000).message("request.invalid"))]
    pub note: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AbsenceNoticed {
    /// L'assenza dà diritto al recupero.
    pub recovery: bool,
    /// Entro quando va fatto il recupero, se scade.
    pub expires_on: Option<NaiveDate>,
}

/// Avviso d'assenza dal portale per una lezione futura; col preavviso e nei limiti della regola
/// diventa un diritto al recupero.
pub(crate) async fn notify(
    account: Uuid,
    person: Uuid,
    a: &AbsenceInput,
) -> Result<AbsenceNoticed, AppError> {
    let (offer, enrollment, starts_at, day) = facts(a.occurrence_id, person).await?;
    let now = crate::support::time::now_utc();
    if starts_at <= now {
        return Err(AppError::OccurrenceInvalid(
            "la lezione è già iniziata".into(),
        ));
    }
    let lesson = Occurrence::find_or_fail(a.occurrence_id).await?;
    if !lesson.active || lesson.state.is_some() {
        return Err(AppError::OccurrenceInvalid(
            "la lezione non si tiene".into(),
        ));
    }
    db::table("absence_notice")
        .insert_or_ignore(values! {
            occurrence_id: a.occurrence_id,
            person_id: person,
            account_id: account,
            note: a.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
        })
        .await?;
    let policy = policy_of(offer).await?;
    let in_time = starts_at - Duration::hours(policy.notice_hours.into()) >= now;
    if !policy.absence_recovery || !in_time {
        return Ok(AbsenceNoticed {
            recovery: false,
            expires_on: None,
        });
    }
    // due avvisi insieme contano uno dopo l'altro
    crate::models::Enrollment::query()
        .filter(crate::models::Enrollment::id.eq(enrollment))
        .lock_for_update()
        .first()
        .await?;
    let (from, to) = period(day, policy.period_months);
    let (first, last) = (from_naive(from), from_naive(to));
    let used = RecoveryCredit::query()
        .join(
            "occurrence",
            Occurrence::id.eq(RecoveryCredit::source_occurrence_id),
        )
        .filter(RecoveryCredit::enrollment_id.eq(enrollment))
        .filter(
            RecoveryCredit::reason.eq("absence_with_notice") & RecoveryCredit::status.ne("void"),
        )
        .filter(db::raw!(
            "((occurrence.starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date between {first} and {last}"
        ))
        .count()
        .await? as i64;
    if policy.max_per_period.is_some_and(|max| used >= max.into()) {
        return Ok(AbsenceNoticed {
            recovery: false,
            expires_on: None,
        });
    }
    let expires_on = policy.expires_at_period_end.then_some(to);
    // una sola per lezione e iscrizione (`on conflict do nothing`)
    let made = db::table("recovery_credit")
        .insert_or_ignore(values! {
            enrollment_id: enrollment,
            source_occurrence_id: a.occurrence_id,
            reason: "absence_with_notice",
            expires_on: expires_on.map(from_naive),
        })
        .await?;
    Ok(AbsenceNoticed {
        recovery: made > 0,
        expires_on,
    })
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OpenRecovery {
    pub occurrence_id: Uuid,
    pub offer_name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub starts_at: DateTime<Utc>,
    /// `cancelled_by_staff`, `absence_with_notice`, `granted`: i contatori restano separati.
    pub reason: String,
    pub expires_on: Option<NaiveDate>,
}

/// Il contatore dei recuperi di una persona: i diritti ancora da usare, con origine e scadenza.
pub(crate) async fn open_of(locale: &str, person: Uuid) -> Result<Vec<OpenRecovery>, AppError> {
    // SQL: il contratto è in chrono (`starts_at`, `expires_on`), che il query builder non legge
    Ok(crate::sql::query(
        "select o.id as occurrence_id, coalesce(f.name_i18n ->> $2, f.name_i18n ->> 'it') as offer_name, o.starts_at,
                r.reason, r.expires_on
         from recovery_credit r
         join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
         join occurrence o on o.tenant_id = r.tenant_id and o.id = r.source_occurrence_id
         join offer f on f.tenant_id = o.tenant_id and f.id = o.offer_id
         where e.person_id = $1 and r.status = 'open'
         order by r.expires_on nulls last, o.starts_at",
    )
    .bind(person)
    .bind(locale).all()
    .await?)
}

/// I diritti al recupero oltre la scadenza decadono (worker).
pub async fn expire() -> Result<u64, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            expired += update!(RecoveryCredit::query().filter(
                RecoveryCredit::status.eq("open")
                    & db::raw!("expires_on < (now() at time zone 'Europe/Rome')::date")
            ) {
                status: "expired",
            })
            .await?;
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "recuperi scaduti", one);
    }
    Ok(expired)
}

#[cfg(test)]
mod tests {
    use super::period;
    use chrono::NaiveDate;

    #[test]
    fn quadrimestri() {
        let d = |y, m, g| NaiveDate::from_ymd_opt(y, m, g).unwrap();
        assert_eq!(period(d(2026, 11, 10), 4), (d(2026, 9, 1), d(2026, 12, 31)));
        assert_eq!(period(d(2027, 2, 28), 4), (d(2027, 1, 1), d(2027, 4, 30)));
        assert_eq!(period(d(2027, 6, 1), 6), (d(2027, 1, 1), d(2027, 6, 30)));
    }
}
