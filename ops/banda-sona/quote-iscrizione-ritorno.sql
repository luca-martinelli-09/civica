-- Annulla ops/banda-sona/quote-iscrizione.sql: toglie dai periodi le quote che aveva collegato.
-- Va lanciato prima dei ritorni di quote-ricollega e periodi-anno-scolastico (ordine inverso).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-iscrizione-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

update membership_period mp set charge_id = null
  from public.ops_banda_quote_iscrizione r
 where mp.id = r.period_id and mp.charge_id = r.charge_id;

drop table public.ops_banda_quote_iscrizione;

select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null) as senza_addebito
  from membership_period;

commit;
