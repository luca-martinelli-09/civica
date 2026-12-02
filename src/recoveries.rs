//! Recuperi per assenza (analisi §15.4.1): di norma un'assenza non si recupera. Se la regola del
//! registro lo prevede, l'assenza avvisata dal portale con il preavviso giusto dà un diritto al
//! recupero, fino a un massimo per periodo e con scadenza a fine periodo; il maestro con
//! `recovery.grant` lo concede anche fuori da queste condizioni. I diritti scaduti decadono.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level, Origin};
use crate::offer_types::OccurrencePolicy;
use crate::permissions::{RECOVERY_GRANT, has};
use crate::tenancy::begin;

/// La regola del registro dell'offerta: quella dell'offerta, del tipo, o la predefinita.
pub(crate) async fn policy_of(
    conn: &mut PgConnection,
    offer: Uuid,
) -> Result<OccurrencePolicy, AppError> {
    let (own, of_type): (Option<Value>, Option<Value>) = sqlx::query_as(
        "select o.occurrence_policy, t.occurrence_policy
         from offer o left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where o.id = $1",
    )
    .bind(offer)
    .fetch_optional(conn)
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
fn period(day: NaiveDate, months: i32) -> (NaiveDate, NaiveDate) {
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
async fn facts(
    conn: &mut PgConnection,
    occurrence: Uuid,
    person: Uuid,
) -> Result<(Uuid, Uuid, DateTime<Utc>, NaiveDate), AppError> {
    let enrollment = crate::register::enrollment_in(conn, occurrence, person)
        .await?
        .ok_or_else(|| AppError::OccurrenceInvalid("persona fuori dall'elenco".into()))?;
    let (offer, starts_at, day): (Uuid, DateTime<Utc>, NaiveDate) = sqlx::query_as(
        "select offer_id, starts_at, (starts_at at time zone 'Europe/Rome')::date from occurrence where id = $1",
    )
    .bind(occurrence)
    .fetch_one(conn)
    .await?;
    Ok((offer, enrollment, starts_at, day))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AbsenceInput {
    pub occurrence_id: Uuid,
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
    conn: &mut PgConnection,
    account: Uuid,
    person: Uuid,
    a: &AbsenceInput,
) -> Result<AbsenceNoticed, AppError> {
    let (offer, enrollment, starts_at, day) = facts(conn, a.occurrence_id, person).await?;
    let now = Utc::now();
    if starts_at <= now {
        return Err(AppError::OccurrenceInvalid(
            "la lezione è già iniziata".into(),
        ));
    }
    sqlx::query(
        "insert into absence_notice (occurrence_id, person_id, account_id, note) values ($1, $2, $3, $4)
         on conflict do nothing",
    )
    .bind(a.occurrence_id)
    .bind(person)
    .bind(account)
    .bind(a.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .execute(&mut *conn)
    .await?;
    let policy = policy_of(conn, offer).await?;
    let in_time = starts_at - Duration::hours(policy.notice_hours.into()) >= now;
    if !policy.absence_recovery || !in_time {
        return Ok(AbsenceNoticed {
            recovery: false,
            expires_on: None,
        });
    }
    let (from, to) = period(day, policy.period_months);
    let used: i64 = sqlx::query_scalar(
        "select count(*) from recovery_credit r join occurrence o on o.tenant_id = r.tenant_id and o.id = r.source_occurrence_id
         where r.enrollment_id = $1 and r.reason = 'absence_with_notice' and r.status <> 'void'
           and (o.starts_at at time zone 'Europe/Rome')::date between $2 and $3",
    )
    .bind(enrollment)
    .bind(from)
    .bind(to)
    .fetch_one(&mut *conn)
    .await?;
    if policy.max_per_period.is_some_and(|max| used >= max.into()) {
        return Ok(AbsenceNoticed {
            recovery: false,
            expires_on: None,
        });
    }
    let expires_on = policy.expires_at_period_end.then_some(to);
    let made = sqlx::query(
        "insert into recovery_credit (enrollment_id, source_occurrence_id, reason, expires_on)
         values ($1, $2, 'absence_with_notice', $3) on conflict do nothing",
    )
    .bind(enrollment)
    .bind(a.occurrence_id)
    .bind(expires_on)
    .execute(&mut *conn)
    .await?;
    Ok(AbsenceNoticed {
        recovery: made.rows_affected() > 0,
        expires_on,
    })
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GrantInput {
    pub person_id: Uuid,
}

/// Il maestro concede il recupero di una lezione a una persona dell'elenco, anche fuori dalla
/// regola. Permesso `recovery.grant`.
#[utoipa::path(post, path = "/occurrences/{id}/recovery-grants", tag = "register", params(("id" = Uuid, Path)),
    request_body = GrantInput, security(("session" = [])),
    responses((status = 201, body = AbsenceNoticed),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn grant(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(occurrence): Path<Uuid>,
    Json(g): Json<GrantInput>,
) -> Result<(StatusCode, Json<AbsenceNoticed>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    if !has(&mut tx, current.id, RECOVERY_GRANT).await? {
        return Err(AppError::Forbidden(RECOVERY_GRANT));
    }
    let (offer, enrollment, _, day) = facts(&mut tx, occurrence, g.person_id).await?;
    let policy = policy_of(&mut tx, offer).await?;
    let expires_on = policy
        .expires_at_period_end
        .then(|| period(day, policy.period_months).1);
    let made = sqlx::query(
        "insert into recovery_credit (enrollment_id, source_occurrence_id, reason, granted_by_person_id, expires_on)
         values ($1, $2, 'granted', $3, $4)
         on conflict (tenant_id, source_occurrence_id, enrollment_id)
             do update set status = 'open', reason = 'granted', granted_by_person_id = $3, expires_on = $4
             where recovery_credit.status = 'void'",
    )
    .bind(enrollment)
    .bind(occurrence)
    .bind(current.person_id)
    .bind(expires_on)
    .execute(&mut *tx)
    .await?;
    if made.rows_affected() == 0 {
        return Err(AppError::OccurrenceInvalid("il recupero c'è già".into()));
    }
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(AbsenceNoticed {
            recovery: true,
            expires_on,
        }),
    ))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OpenRecovery {
    pub occurrence_id: Uuid,
    pub offer_name: String,
    pub starts_at: DateTime<Utc>,
    /// `cancelled_by_staff`, `absence_with_notice`, `granted`: i contatori restano separati.
    pub reason: String,
    pub expires_on: Option<NaiveDate>,
}

/// Il contatore dei recuperi di una persona: i diritti ancora da usare, con origine e scadenza.
pub(crate) async fn open_of(
    conn: &mut PgConnection,
    locale: &str,
    person: Uuid,
) -> Result<Vec<OpenRecovery>, AppError> {
    Ok(sqlx::query_as(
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
    .bind(locale)
    .fetch_all(conn)
    .await?)
}

/// I diritti al recupero oltre la scadenza decadono (worker).
pub async fn expire(pool: &PgPool) -> Result<u64, AppError> {
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = async {
            let mut tx = begin(pool, tenant).await?;
            expired += sqlx::query(
                "update recovery_credit set status = 'expired'
                 where status = 'open' and expires_on < (now() at time zone 'Europe/Rome')::date",
            )
            .execute(&mut *tx)
            .await?
            .rows_affected();
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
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
