-- Annulla ops/banda-sona/quote-nel-corso.sql: toglie dai periodi le iscrizioni che aveva segnato.
-- Va lanciato prima del ritorno di quote-iscrizione (ordine inverso).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-nel-corso-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

update membership_period mp set enrollment_id = null
  from public.ops_banda_quote_nel_corso r
 where mp.id = r.period_id and mp.enrollment_id = r.enrollment_id;

drop table public.ops_banda_quote_nel_corso;

select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null and enrollment_id is not null) as nel_corso,
       count(*) filter (where charge_id is null and enrollment_id is null) as senza_quota
  from membership_period;

commit;
