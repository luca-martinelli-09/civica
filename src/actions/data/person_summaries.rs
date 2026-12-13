//! Le query di `http::handlers::person_summaries`.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::actions::register::enrolled_in;
use crate::models::Enrollment;
use crate::sql::Fetch as _;

/// I conteggi e i totali della scheda, contati come gli elenchi delle sezioni.
#[derive(sqlx::FromRow)]
pub struct Counts {
    pub cards: i64,
    pub standing_groups: i64,
    pub enrollments: i64,
    pub passes: i64,
    pub lessons: i64,
    pub running: Vec<String>,
    pub bookings: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub next_booking_at: Option<DateTime<Utc>>,
    pub next_booking_space: Option<String>,
    pub engagements: i64,
    pub compensations: i64,
    pub expense_claims: i64,
    pub charges: i64,
    pub open_cents: i64,
    pub overdue_cents: i64,
    pub documents: i64,
    pub guardians: i64,
    pub wards: i64,
    pub relationships: i64,
}

/// Le lezioni degli ultimi 90 giorni in cui la persona è nell'elenco (come `register::lessons_of`):
/// nell'elenco dell'occorrenza (`enrolled_in!`), con un recupero o con una presenza segnata.
const LESSONS: &str = concat!(
    "(select count(*) from (
        select id, offer_id, origin, assignment_id, enrollment_id,
               ((starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date as day
        from occurrence
        where starts_at < (now() at time zone 'utc') and ends_at > (now() at time zone 'utc') - interval '90 days'
          and offer_id in (select offer_id from enrollment where person_id = $1)) o
      where exists (select 1 from attendance a where a.occurrence_id = o.id and a.person_id = $1)
         or exists (select 1 from recovery_credit r join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
                    where r.used_by_occurrence_id = o.id and e.person_id = $1)
         or exists (select 1 from enrollment e where e.person_id = $1 and ",
    enrolled_in!(),
    "))"
);

/// Tutti i numeri della persona in una query: `$1` la persona, `$2` gli stati di chi frequenta,
/// `$3` la lingua dei nomi. Le prenotazioni sono quelle di un anno prima e uno dopo, come la sezione.
pub async fn counts(person: Uuid, locale: &str) -> laravel::Result<Counts> {
    // SQL: sottoquery scalari in una sola andata, con le condizioni degli elenchi delle sezioni
    crate::sql::query_built(&format!(
        "with b as (select b.starts_at, b.status, coalesce(s.name_i18n ->> $3, s.name_i18n ->> 'it') as space_name
                    from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
                    where b.person_id = $1
                      and b.starts_at < (now() at time zone 'utc') + interval '365 days'
                      and b.ends_at > (now() at time zone 'utc') - interval '365 days'),
              next as (select starts_at, space_name from b
                       where starts_at > (now() at time zone 'utc') and status <> 'cancelled'
                       order by starts_at limit 1),
              open as (select i.due_date, i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                 join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                 where pa.installment_id = i.id and p.status = 'succeeded'), 0) as left_cents
                       from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                       where c.party_id = $1 and c.cancelled_at is null and i.cancelled_at is null)
         select (select count(*) from card where person_id = $1) as cards,
                (select count(*) from standing_group_membership where person_id = $1) as standing_groups,
                (select count(*) from enrollment where person_id = $1) as enrollments,
                (select count(*) from pass t join enrollment e on e.tenant_id = t.tenant_id and e.id = t.enrollment_id
                 where t.person_id = $1 and e.status in ('active', 'trial')) as passes,
                {LESSONS} as lessons,
                array(select coalesce(o.name_i18n ->> $3, o.name_i18n ->> 'it')
                      from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
                      where e.person_id = $1 and e.status = 'active' order by e.created_at desc)
                  || array(select coalesce(g.name_i18n ->> $3, g.name_i18n ->> 'it')
                           from standing_group_membership m join standing_group g on g.tenant_id = m.tenant_id and g.id = m.standing_group_id
                           where m.person_id = $1 and m.valid_to is null order by m.valid_from desc) as running,
                (select count(*) from b) as bookings,
                (select starts_at from next) as next_booking_at,
                (select space_name from next) as next_booking_space,
                (select count(*) from engagement where person_id = $1) as engagements,
                (select count(*) from compensation c join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
                 where g.person_id = $1) as compensations,
                (select count(*) from expense_claim where person_id = $1) as expense_claims,
                (select count(*) from charge where party_id = $1) as charges,
                (select coalesce(sum(left_cents), 0) from open where left_cents > 0)::bigint as open_cents,
                (select coalesce(sum(left_cents), 0) from open
                 where left_cents > 0 and due_date < (now() at time zone 'Europe/Rome')::date)::bigint as overdue_cents,
                (select count(*) from person_document where person_id = $1) as documents,
                (select count(*) from guardianship g join person p on p.tenant_id = g.tenant_id and p.id = g.guardian_id
                 where g.ward_id = $1 and p.deleted_at is null and p.merged_into_person_id is null) as guardians,
                (select count(*) from guardianship g join person p on p.tenant_id = g.tenant_id and p.id = g.ward_id
                 where g.guardian_id = $1 and p.deleted_at is null and p.merged_into_person_id is null) as wards,
                (select count(*) from person_relationship where person_id = $1) as relationships"
    ))
    .bind(person)
    .bind(Enrollment::ATTENDING.to_vec())
    .bind(locale)
    .one()
    .await
}
