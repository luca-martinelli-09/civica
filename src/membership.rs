//! Stato del socio (analisi M3). Il pagamento della quota crea un periodo coperto; lo stato si
//! calcola dalle regole dell'entità: per ogni socio la prima regola automatica che corrisponde,
//! prima quelle del suo tipo di tessera e poi quelle generali, nell'ordine `sort`. Uno stato
//! assegnato a mano non viene sovrascritto dal calcolo.

use chrono::{Datelike, Months, NaiveDate};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::AppError;

/// Durata di un tipo di tessera in mesi e giorni (gli intervalli di PostgreSQL senza le ore).
#[derive(Clone, Copy, Debug)]
pub struct Duration {
    pub months: i32,
    pub days: i32,
}

fn add(d: NaiveDate, by: Duration, sign: i32) -> NaiveDate {
    let months = Months::new(by.months.unsigned_abs());
    let d = if by.months * sign >= 0 {
        d.checked_add_months(months)
    } else {
        d.checked_sub_months(months)
    }
    .unwrap_or(d);
    d + chrono::Duration::days(i64::from(by.days * sign))
}

/// Mese-giorno (`10-01`) nell'anno dato; il 29 febbraio diventa il 28 negli anni non bisestili.
fn month_day(year: i32, md: &str) -> Option<NaiveDate> {
    let (m, d) = md.split_once('-')?;
    let (m, d) = (m.parse().ok()?, d.parse().ok()?);
    NaiveDate::from_ymd_opt(year, m, d).or_else(|| NaiveDate::from_ymd_opt(year, m, d - 1))
}

/// Periodo coperto da una quota pagata in un giorno. Fisso: il periodo che contiene il giorno,
/// e dal giorno di passaggio anche quello dopo (chi paga a ottobre è coperto fino a fine anno
/// prossimo). Mobile: dal giorno del pagamento per la durata.
pub fn period_for(
    rolling: bool,
    duration: Duration,
    fixed_start: Option<&str>,
    rollover_day: Option<&str>,
    paid_on: NaiveDate,
) -> Option<(NaiveDate, NaiveDate)> {
    let last_day = |start: NaiveDate| add(start, duration, 1) - chrono::Duration::days(1);
    if rolling {
        return Some((paid_on, last_day(paid_on)));
    }
    let mut start = month_day(paid_on.year(), fixed_start?)?;
    while start > paid_on {
        start = add(start, duration, -1);
    }
    while add(start, duration, 1) <= paid_on {
        start = add(start, duration, 1);
    }
    let mut end = last_day(start);
    if let Some(md) = rollover_day {
        let mut rollover = month_day(start.year(), md)?;
        if rollover < start {
            rollover = month_day(start.year() + 1, md)?;
        }
        if rollover <= end && paid_on >= rollover {
            end = last_day(end + chrono::Duration::days(1));
        }
    }
    Some((start, end))
}

/// Cambio di stato di un socio.
#[derive(Debug, sqlx::FromRow, serde::Serialize, utoipa::ToSchema)]
pub struct StatusChange {
    pub membership_id: Uuid,
    pub from_code: Option<String>,
    pub to_code: Option<String>,
}

/// Ricalcola lo stato dei soci attivi non fissati a mano (tutti, o uno) a un giorno, scrive i
/// cambi nello storico e li restituisce. È lo stesso calcolo della notte, dei pagamenti e
/// dell'anteprima di una modifica delle regole (che poi annulla la transazione).
pub async fn recompute(
    conn: &mut PgConnection,
    membership: Option<Uuid>,
    as_of: NaiveDate,
    reason: &str,
) -> Result<Vec<StatusChange>, AppError> {
    const ANCHOR: &str = "case {a} when 'application' then ctx.application_on when 'admission' then ctx.admitted_on
                          when 'period_start' then ctx.period_start when 'period_end' then ctx.period_end end";
    let start = ANCHOR.replace("{a}", "r.start_anchor");
    let end = ANCHOR.replace("{a}", "r.end_anchor");
    let sql = format!(
        "with ctx as (
             select m.id, m.legal_entity_id, m.membership_type_id, m.status_code, m.admitted_on,
                    a.submitted_at::date as application_on, p.starts_on as period_start, p.ends_on as period_end
             from membership m
             left join membership_application a on a.tenant_id = m.tenant_id and a.id = m.application_id
             left join lateral (select starts_on, ends_on from membership_period p
                                where p.tenant_id = m.tenant_id and p.membership_id = m.id
                                order by ends_on desc limit 1) p on true
             where m.ended_on is null and not m.status_is_manual and ($1::uuid is null or m.id = $1)
         ), next as (
             select ctx.id, ctx.status_code as old, (
                 select r.code from membership_status_rule r
                 where r.legal_entity_id = ctx.legal_entity_id and not r.is_manual
                   and (r.membership_type_id is null or r.membership_type_id = ctx.membership_type_id)
                   and ({start}) + r.start_offset <= $2
                   and (r.end_anchor is null or $2 <= ({end}) + r.end_offset)
                 order by r.membership_type_id is null, r.sort, r.code limit 1) as new
             from ctx
         ), changed as (
             update membership m set status_code = next.new from next
             where m.id = next.id and m.status_code is distinct from next.new
             returning m.id, next.old, next.new
         )
         insert into membership_status_change (membership_id, from_code, to_code, reason, by_account_id)
         select id, old, new, $3, null from changed
         returning membership_id, from_code, to_code"
    );
    Ok(sqlx::query_as(&sql)
        .bind(membership)
        .bind(as_of)
        .bind(reason)
        .fetch_all(conn)
        .await?)
}

/// Calcolo di ogni ora in tutti gli enti attivi: a mezzanotte (entro l'ora) gli stati seguono
/// il calendario anche senza pagamenti o modifiche.
pub async fn recompute_all(pool: &sqlx::PgPool) -> Result<usize, AppError> {
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let mut changed = 0;
    for tenant in tenants {
        let one = async {
            let mut tx = crate::tenancy::begin(pool, tenant).await?;
            let today = crate::tenancy::today(&mut tx).await?;
            changed += recompute(&mut tx, None, today, "calcolo automatico")
                .await?
                .len();
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "stato dei soci", one);
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    const YEAR: Duration = Duration {
        months: 12,
        days: 0,
    };

    #[test]
    fn anno_solare_con_passaggio_al_primo_ottobre() {
        let banda = |paid| period_for(false, YEAR, Some("01-01"), Some("10-01"), d(paid)).unwrap();
        assert_eq!(banda("2026-03-15"), (d("2026-01-01"), d("2026-12-31")));
        assert_eq!(banda("2026-09-30"), (d("2026-01-01"), d("2026-12-31")));
        // dal 1° ottobre la quota copre anche l'anno dopo
        assert_eq!(banda("2026-10-01"), (d("2026-01-01"), d("2027-12-31")));
    }

    #[test]
    fn anno_sportivo_e_periodo_mobile() {
        let sport = period_for(false, YEAR, Some("09-01"), None, d("2027-02-10")).unwrap();
        assert_eq!(sport, (d("2026-09-01"), d("2027-08-31")));
        let rolling = period_for(true, YEAR, None, None, d("2026-05-20")).unwrap();
        assert_eq!(rolling, (d("2026-05-20"), d("2027-05-19")));
        let semester = Duration { months: 6, days: 0 };
        let half = period_for(false, semester, Some("01-01"), None, d("2026-08-03")).unwrap();
        assert_eq!(half, (d("2026-07-01"), d("2026-12-31")));
    }
}
