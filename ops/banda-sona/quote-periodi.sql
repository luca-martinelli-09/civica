-- Collega i periodi di copertura dei soci di banda-sona agli addebiti «Quota associativa AAAA»
-- importati, così la scheda Tesseramento mostra importo, data e metodo dell'incasso.
--
-- Nell'importazione i periodi (membership_period, source manual) sono arrivati senza charge_id:
-- anche nel vecchio database il legame non c'era. La quota «AAAA» si paga nell'autunno
-- precedente (anno scolastico), e il periodo importato è l'anno solare dell'incasso: per
-- questo la chiave è persona + anno del primo incasso valido = anno del periodo.
-- Si collega solo dove l'abbinamento è univoco da entrambe le parti; gli addebiti annullati
-- («Doppione: quota già nel pagamento del corso») restano fuori.
--
-- Idempotente: tocca solo i periodi ancora senza addebito. Ritorno: quote-periodi-ritorno.sql.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-periodi.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

-- l'elenco dei collegamenti fatti, per il ritorno (tabella di servizio, la toglie il ritorno)
create table if not exists public.ops_banda_quote_periodi (
    period_id uuid primary key,
    charge_id uuid not null,
    linked_at timestamp not null default (now() at time zone 'utc')
);

with quota as (
    select c.id, c.person_id,
           (select min(extract(year from p.received_on))::int
              from installment i
              join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
              join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
             where i.charge_id = c.id and p.status not in ('failed', 'cancelled')) as paid_year
      from charge c
     where c.source = 'manual'
       and c.description like 'Quota associativa%'
       and c.cancelled_at is null
       and not exists (select 1 from membership_period x where x.charge_id = c.id)
),
period as (
    select mp.id, m.person_id, extract(year from mp.starts_on)::int as year
      from membership_period mp
      join membership m on m.tenant_id = mp.tenant_id and m.id = mp.membership_id
     where mp.charge_id is null
),
pair as (
    select p.id as period_id, q.id as charge_id
      from period p
      join quota q on q.person_id = p.person_id and q.paid_year = p.year
),
sure as (
    select period_id, charge_id from pair
     where period_id in (select period_id from pair group by 1 having count(*) = 1)
       and charge_id in (select charge_id from pair group by 1 having count(*) = 1)
),
linked as (
    update membership_period mp set charge_id = s.charge_id
      from sure s
     where mp.id = s.period_id and mp.charge_id is null
    returning mp.id, mp.charge_id
)
insert into public.ops_banda_quote_periodi (period_id, charge_id)
select id, charge_id from linked
on conflict (period_id) do nothing;

select count(*) as periodi_collegati_in_tutto from public.ops_banda_quote_periodi;
select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null) as senza_addebito
  from membership_period;

commit;
