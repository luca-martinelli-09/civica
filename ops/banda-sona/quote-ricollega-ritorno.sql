-- Annulla ops/banda-sona/quote-ricollega.sql: rimette a ogni periodo toccato la quota di prima.
-- Va lanciato PRIMA di periodi-anno-scolastico-ritorno.sql (ordine inverso).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-ricollega-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

update membership_period mp set charge_id = null
  from public.ops_banda_quote_ricollegate r where mp.id = r.period_id;
update membership_period mp set charge_id = r.old_charge_id
  from public.ops_banda_quote_ricollegate r where mp.id = r.period_id and r.old_charge_id is not null;

drop table public.ops_banda_quote_ricollegate;

select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null) as senza_addebito
  from membership_period;

commit;
