-- Ricollega le quote di banda-sona ai periodi con la causale, DOPO periodi-anno-scolastico.sql.
--
-- Con i periodi ad anno scolastico la quota «Quota associativa AAAA» copre la stagione che
-- inizia il 01/09 dell'anno AAAA-1. quote-periodi.sql aveva abbinato per anno dell'incasso, che
-- sbaglia stagione quando la quota è pagata in ritardo. Qui la chiave è persona + stagione
-- (anno d'inizio del periodo = AAAA-1), solo sui periodi che iniziano il 01/09 e solo dove
-- l'abbinamento è univoco da entrambe le parti; gli addebiti annullati restano fuori.
-- Un periodo che ha già la quota giusta non cambia; uno con una quota che spetta a un altro
-- periodo la cede; gli altri collegamenti restano come sono.
--
-- Idempotente; annota i valori di prima per il ritorno (quote-ricollega-ritorno.sql).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-ricollega.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

do $$
begin
    if not exists (select 1 from information_schema.tables where table_name = 'ops_banda_periodi_date') then
        raise exception 'prima va applicato periodi-anno-scolastico.sql';
    end if;
end $$;

create table if not exists public.ops_banda_quote_ricollegate (
    period_id uuid primary key,
    old_charge_id uuid,
    changed_at timestamp not null default (now() at time zone 'utc')
);

create temp table desired on commit drop as
with quota as (
    select c.id, c.person_id, substring(c.description from '[0-9]{4}')::int as label
      from charge c
     where c.source = 'manual'
       and c.description like 'Quota associativa%'
       and c.cancelled_at is null
),
season as (
    select mp.id, m.person_id, extract(year from mp.starts_on)::int as year
      from membership_period mp
      join membership m on m.tenant_id = mp.tenant_id and m.id = mp.membership_id
     where to_char(mp.starts_on, 'MM-DD') = '09-01'
),
pair as (
    select s.id as period_id, q.id as charge_id
      from season s
      join quota q on q.person_id = s.person_id and q.label = s.year + 1
)
select period_id, charge_id from pair
 where period_id in (select period_id from pair group by 1 having count(*) = 1)
   and charge_id in (select charge_id from pair group by 1 having count(*) = 1);

-- i periodi che cambiano: quelli con la quota sbagliata o senza, e quelli che tengono una quota
-- che spetta a un altro periodo
create temp table change on commit drop as
select mp.id as period_id, mp.charge_id as old_charge_id, d.charge_id as new_charge_id
  from membership_period mp
  join desired d on d.period_id = mp.id
 where mp.charge_id is distinct from d.charge_id
union all
select mp.id, mp.charge_id, null
  from membership_period mp
 where mp.id not in (select period_id from desired)
   and mp.charge_id in (select charge_id from desired);

insert into public.ops_banda_quote_ricollegate (period_id, old_charge_id)
select period_id, old_charge_id from change
on conflict (period_id) do nothing;

-- prima si liberano le quote, poi si assegnano
update membership_period mp set charge_id = null from change c where mp.id = c.period_id;
update membership_period mp set charge_id = c.new_charge_id
  from change c where mp.id = c.period_id and c.new_charge_id is not null;

select count(*) as abbinamenti_certi from desired;
select count(*) filter (where new_charge_id is not null and old_charge_id is null) as nuovi,
       count(*) filter (where new_charge_id is not null and old_charge_id is not null) as spostati,
       count(*) filter (where new_charge_id is null) as liberati
  from change;
select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null) as senza_addebito
  from membership_period;

commit;
