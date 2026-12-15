//! I numeri del cruscotto nella home: soci, incassi, scadenze, attività più frequentate, iscritti
//! per sezione. Ogni riquadro si calcola solo se chi accede lo ha scelto e ne ha il permesso.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::models::Enrollment;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MonthValue {
    /// Il primo giorno del mese.
    pub month: NaiveDate,
    pub value: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct MembersWidget {
    pub active: i64,
    /// I soci alla fine di ognuno degli ultimi dodici mesi (oggi, per quello in corso).
    pub months: Vec<MonthValue>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RevenueWidget {
    pub month_cents: i64,
    /// Dal primo gennaio.
    pub year_cents: i64,
    /// Gli incassi di ognuno degli ultimi dodici mesi, in centesimi.
    pub months: Vec<MonthValue>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ExpiringDocuments {
    pub document_type_id: Uuid,
    /// Il tipo di documento (certificato medico, documento d'identità…).
    pub name: String,
    pub expired: i64,
    /// In scadenza, coi giorni di preavviso del tipo.
    pub expiring: i64,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DeadlinesWidget {
    /// I tipi con documenti scaduti o in scadenza, di chi frequenta, è socio o collabora.
    #[sqlx(skip)]
    pub documents: Vec<ExpiringDocuments>,
    /// Le rate scadute con ancora qualcosa da pagare.
    pub overdue_count: i64,
    pub overdue_cents: i64,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TopOffer {
    pub offer_id: Uuid,
    pub name: String,
    /// Le presenze degli ultimi 30 giorni.
    pub presences: i64,
    /// Le lezioni con almeno una presenza o un'assenza registrata.
    pub lessons: i64,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SectionCount {
    pub section_id: Uuid,
    pub name: String,
    pub count: i64,
}

/// Gli ultimi dodici mesi, dal più vecchio: il primo giorno e l'ultimo (oggi, per quello in corso).
const MONTHS: &str = "months as (
    select d::date as month,
           least((d + interval '1 month - 1 day')::date, (now() at time zone 'Europe/Rome')::date) as last_day
    from generate_series(date_trunc('month', now() at time zone 'Europe/Rome') - interval '11 months',
                         date_trunc('month', now() at time zone 'Europe/Rome'), interval '1 month') d)";

pub(crate) async fn members() -> laravel::Result<MembersWidget> {
    // SQL: i soci (persone ed enti) ammessi e non usciti alla fine di ogni mese
    let months: Vec<MonthValue> = crate::sql::query_built(&format!(
        "with {MONTHS}
         select m.month, (select count(*) from membership s
                          where s.admitted_on <= m.last_day and (s.ended_on is null or s.ended_on > m.last_day)) as value
         from months m order by m.month"
    ))
    .all()
    .await?;
    Ok(MembersWidget {
        active: months.last().map_or(0, |m| m.value),
        months,
    })
}

pub(crate) async fn revenue() -> laravel::Result<RevenueWidget> {
    // SQL: gli incassi riusciti (il credito non è denaro che entra) per mese di ricezione
    let months: Vec<MonthValue> = crate::sql::query_built(&format!(
        "with {MONTHS}
         select m.month, coalesce((select sum(p.amount_cents) from payment p
                                   where p.status = 'succeeded' and p.method <> 'credit'
                                     and p.received_on between m.month and m.last_day), 0)::bigint as value
         from months m order by m.month"
    ))
    .all()
    .await?;
    use chrono::Datelike as _;
    let year = months.last().map(|m| m.month.year());
    Ok(RevenueWidget {
        month_cents: months.last().map_or(0, |m| m.value),
        year_cents: months
            .iter()
            .filter(|m| Some(m.month.year()) == year)
            .map(|m| m.value)
            .sum(),
        months,
    })
}

pub(crate) async fn deadlines(locale: &str) -> laravel::Result<DeadlinesWidget> {
    // SQL: l'ultimo documento di ogni tipo di ciascuna persona attiva (`distinct on`) col suo
    // semaforo (`LIGHT`), contato per tipo
    let documents = crate::sql::query_built(&format!(
        "select x.document_type_id, x.name, count(*) filter (where x.l = 'expired') as expired,
                count(*) filter (where x.l = 'expiring') as expiring
         from (select distinct on (d.person_id, d.document_type_id) d.document_type_id,
                      coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as name, {} as l
               from person_document d
               join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
               join person p on p.tenant_id = d.tenant_id and p.id = d.person_id
               where t.active and p.deleted_at is null and p.deceased_on is null
                 and (exists (select 1 from enrollment e where e.person_id = p.id and e.status = any($2))
                      or exists (select 1 from membership m where m.person_id = p.id and m.ended_on is null)
                      or exists (select 1 from engagement g where g.person_id = p.id
                                 and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)))
               order by d.person_id, d.document_type_id, d.expires_on desc nulls last, d.created_at desc) x
         group by x.document_type_id, x.name having count(*) filter (where x.l in ('expired', 'expiring')) > 0
         order by expired desc, expiring desc, x.name",
        crate::actions::documents::LIGHT
    ))
    .bind(locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .all()
    .await?;
    // SQL: le rate aperte col residuo (`actions::dunning::OPEN`)
    let overdue: DeadlinesWidget = crate::sql::query_built(&format!(
        "select count(*) as overdue_count, coalesce(sum(x.left_cents), 0)::bigint as overdue_cents
         from ({} and i.due_date < (now() at time zone 'Europe/Rome')::date) x where x.left_cents > 0",
        crate::actions::dunning::OPEN
    ))
    .one()
    .await?;
    Ok(DeadlinesWidget {
        documents,
        ..overdue
    })
}

pub(crate) async fn top_offers(locale: &str) -> laravel::Result<Vec<TopOffer>> {
    // SQL: le presenze che contano (gli stati del tipo di offerta, o i predefiniti `$2`) delle
    // lezioni degli ultimi 30 giorni
    crate::sql::query(
        "select o.offer_id, coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as name,
                count(*) filter (where exists (
                    select 1 from jsonb_array_elements(coalesce(t.attendance_states, $2)) s
                    where s ->> 'code' = a.status and (s ->> 'counts_as_present')::boolean)) as presences,
                count(distinct o.id) as lessons
         from attendance a
         join occurrence o on o.tenant_id = a.tenant_id and o.id = a.occurrence_id
         join offer f on f.tenant_id = o.tenant_id and f.id = o.offer_id
         left join offer_type t on t.tenant_id = f.tenant_id and t.id = f.offer_type_id
         where o.starts_at >= (now() at time zone 'utc') - interval '30 days' and o.starts_at <= (now() at time zone 'utc')
         group by o.offer_id, f.name_i18n
         order by presences desc, name limit 5",
    )
    .bind(locale)
    .bind(serde_json::json!(
        crate::actions::offer_types::default_attendance()
    ))
    .all()
    .await
}

pub(crate) async fn by_section(locale: &str) -> laravel::Result<Vec<SectionCount>> {
    // SQL: le persone iscritte (una volta per sezione) con il posto
    crate::sql::query(
        "select s.id as section_id, coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as name,
                count(distinct e.person_id) as count
         from enrollment e
         join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         join section s on s.tenant_id = f.tenant_id and s.id = f.section_id
         where e.status = any($2)
         group by s.id, s.name_i18n order by count desc, name",
    )
    .bind(locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .all()
    .await
}
