-- Segna sui periodi di banda-sona la quota associativa compresa nel prezzo del corso.
--
-- Fino al 2024/25 la quota non aveva un addebito suo: era dentro l'addebito «Corso …» dell'iscrizione.
-- Qui il periodo senza quota prende l'iscrizione al corso (membership_period.enrollment_id) quando
-- persona e stagione (inizio del periodo = inizio della stagione) coincidono con un solo addebito
-- «Corso …» valido della stagione e l'iscrizione non è già di un altro periodo. Chi ha più iscrizioni
-- ai corsi nella stagione si salta e si conta fra gli ambigui. Da lanciare dopo quote-iscrizione.sql.
--
-- Idempotente; annota i periodi toccati per il ritorno (quote-nel-corso-ritorno.sql).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-nel-corso.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

create table if not exists public.ops_banda_quote_nel_corso (
    period_id uuid primary key,
    enrollment_id uuid not null,
    changed_at timestamp not null default (now() at time zone 'utc')
);

-- un periodo con più addebiti «Corso …» nella stagione resta con più righe, e quindi ambiguo
create temp table pair on commit drop as
select mp.id as period_id, c.enrollment_id
  from membership_period mp
  join membership m on m.tenant_id = mp.tenant_id and m.id = mp.membership_id
  join season s on s.tenant_id = mp.tenant_id and s.starts_on = mp.starts_on
  join charge c on c.tenant_id = mp.tenant_id and c.person_id = m.person_id and c.season_id = s.id
 where mp.charge_id is null
   and mp.enrollment_id is null
   and c.description like 'Corso%'
   and c.cancelled_at is null
   and c.enrollment_id is not null
   and not exists (select 1 from membership_period o where o.enrollment_id = c.enrollment_id);

create temp table sure on commit drop as
select * from pair
 where period_id in (select period_id from pair group by 1 having count(*) = 1)
   and enrollment_id in (select enrollment_id from pair group by 1 having count(*) = 1);

insert into public.ops_banda_quote_nel_corso (period_id, enrollment_id)
select period_id, enrollment_id from sure
on conflict (period_id) do nothing;

update membership_period mp set enrollment_id = s.enrollment_id from sure s where mp.id = s.period_id;

select count(*) as collegati_ora from sure;
select count(distinct period_id) as ambigui from pair where period_id not in (select period_id from sure);
select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null and enrollment_id is not null) as nel_corso,
       count(*) filter (where charge_id is null and enrollment_id is null) as senza_quota
  from membership_period;

commit;
