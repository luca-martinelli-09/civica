-- Annulla ops/banda-sona/quote-periodi.sql: toglie l'addebito ai periodi che lo script ha
-- collegato (solo se è ancora quello), poi elimina l'elenco.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-periodi-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

update membership_period mp set charge_id = null
  from public.ops_banda_quote_periodi l
 where mp.id = l.period_id and mp.charge_id = l.charge_id;

drop table public.ops_banda_quote_periodi;

select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null) as senza_addebito
  from membership_period;

commit;
