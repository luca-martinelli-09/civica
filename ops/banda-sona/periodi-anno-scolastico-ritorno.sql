-- Annulla ops/banda-sona/periodi-anno-scolastico.sql: rimette le date di prima ai periodi che lo
-- script ha spostato, poi elimina l'elenco. Lo stato dei soci lo ricalcola il lavoro di ogni ora.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/periodi-anno-scolastico-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

update membership_period mp
   set starts_on = d.old_starts_on, ends_on = d.old_ends_on
  from public.ops_banda_periodi_date d
 where mp.id = d.period_id;

drop table public.ops_banda_periodi_date;

select to_char(starts_on, 'MM-DD') || ' → ' || to_char(ends_on, 'MM-DD') as intervallo, count(*)
  from membership_period group by 1 order by 2 desc;

commit;
