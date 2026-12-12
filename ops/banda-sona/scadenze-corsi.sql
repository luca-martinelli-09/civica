-- Rimette le scadenze vere alle rate dei corsi della Scuola di musica di banda-sona.
--
-- L'importazione ha dato a tutte le 629 rate dei corsi (stagioni dal 2019/20 al 2025/26) la stessa
-- scadenza, il 04/11/2026 (il giorno dell'importazione), e l'anno 2026 all'addebito. Il prospetto
-- «atteso e incassato» conta l'atteso per scadenza e l'incassato per data dell'incasso: così il 2026
-- mostrava come atteso sette anni di corsi già pagati negli anni giusti.
--
-- Ogni rata pagata prende come scadenza la data del primo incasso che la copre, e l'addebito l'anno
-- di quella data. Le rate senza nessun incasso restano al 04/11/2026: sono debiti della stagione in
-- corso e anticiparle le farebbe risultare scadute (con i solleciti).
--
-- Idempotente; annota in public.ops_banda_scadenze_corsi i valori di prima, per il ritorno esatto
-- (scadenze-corsi-ritorno.sql).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/scadenze-corsi.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

create table if not exists public.ops_banda_scadenze_corsi (
    installment_id uuid primary key,
    charge_id uuid not null,
    old_due_date date not null,
    old_fiscal_year integer,
    new_due_date date not null,
    changed_at timestamp not null default (now() at time zone 'utc')
);

create temp table target on commit drop as
select i.id as installment_id, c.id as charge_id, i.due_date as old_due_date,
       c.fiscal_year as old_fiscal_year, first_pay.received_on as new_due_date
  from installment i
  join charge c on c.id = i.charge_id
  join section s on s.id = c.section_id and s.code = 'scuola-di-musica'
  join lateral (
      select p.received_on from payment_allocation a
        join payment p on p.id = a.payment_id and p.status = 'succeeded'
       where a.installment_id = i.id
       order by p.received_on, p.id limit 1) first_pay on true
 where c.source = 'enrollment'
   and i.due_date = date '2026-11-04'
   and i.cancelled_at is null and c.cancelled_at is null
   and first_pay.received_on <> i.due_date
   and not exists (select 1 from public.ops_banda_scadenze_corsi o where o.installment_id = i.id);

insert into public.ops_banda_scadenze_corsi (installment_id, charge_id, old_due_date, old_fiscal_year, new_due_date)
select installment_id, charge_id, old_due_date, old_fiscal_year, new_due_date from target;

update installment i set due_date = t.new_due_date from target t where t.installment_id = i.id;
update charge c set fiscal_year = extract(year from t.new_due_date)::int from target t where t.charge_id = c.id;

select count(*) as rate_spostate, sum(i.amount_cents) / 100 as euro
  from target t join installment i on i.id = t.installment_id;

select extract(year from i.due_date)::int as anno, count(*) as rate, sum(i.amount_cents) / 100 as euro
  from installment i join charge c on c.id = i.charge_id
  join section s on s.id = c.section_id and s.code = 'scuola-di-musica'
 where i.cancelled_at is null and c.cancelled_at is null
 group by 1 order by 1;

commit;
