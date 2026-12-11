-- Collega ai periodi di banda-sona la quota associativa addebitata con l'iscrizione al corso.
--
-- Dal 2025/26 l'iscrizione al corso porta addebiti separati, fra cui «Quota associativa per
-- tesseramento» (source = 'enrollment'). Qui il periodo ad anno scolastico senza quota prende
-- quell'addebito quando persona e stagione (inizio del periodo = inizio della stagione)
-- coincidono, l'abbinamento è univoco da entrambe le parti e l'addebito non è già di un altro
-- periodo. Da lanciare dopo periodi-anno-scolastico.sql e quote-ricollega.sql.
--
-- Idempotente; annota i periodi toccati per il ritorno (quote-iscrizione-ritorno.sql).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-iscrizione.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

create table if not exists public.ops_banda_quote_iscrizione (
    period_id uuid primary key,
    charge_id uuid not null,
    changed_at timestamp not null default (now() at time zone 'utc')
);

create temp table pair on commit drop as
select mp.id as period_id, c.id as charge_id
  from membership_period mp
  join membership m on m.tenant_id = mp.tenant_id and m.id = mp.membership_id
  join season s on s.tenant_id = mp.tenant_id and s.starts_on = mp.starts_on
  join charge c on c.tenant_id = mp.tenant_id and c.person_id = m.person_id and c.season_id = s.id
 where mp.charge_id is null
   and c.source = 'enrollment'
   and c.description like 'Quota associativa%'
   and c.cancelled_at is null
   and not exists (select 1 from membership_period o where o.charge_id = c.id);

create temp table sure on commit drop as
select * from pair
 where period_id in (select period_id from pair group by 1 having count(*) = 1)
   and charge_id in (select charge_id from pair group by 1 having count(*) = 1);

insert into public.ops_banda_quote_iscrizione (period_id, charge_id)
select period_id, charge_id from sure
on conflict (period_id) do nothing;

update membership_period mp set charge_id = s.charge_id from sure s where mp.id = s.period_id;

select count(*) as collegati_ora from sure;
select count(distinct period_id) as ambigui from pair where period_id not in (select period_id from sure);
select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null) as senza_addebito
  from membership_period;

commit;
