-- Annulla ops/banda-sona/periodi-doppi.sql: reinserisce identiche le righe eliminate (salvate
-- intere in public.ops_banda_periodi_doppi), poi elimina l'elenco. Va lanciato PRIMA dei ritorni
-- degli script precedenti (quote-*, periodi-anno-scolastico), che possono nominare quelle righe.
-- Lo stato dei soci lo ricalcola il lavoro di ogni ora.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/periodi-doppi-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

insert into membership_period
select (jsonb_populate_record(null::membership_period, d.riga)).*
  from public.ops_banda_periodi_doppi d
 where not exists (select 1 from membership_period p where p.id = d.period_id);

drop table public.ops_banda_periodi_doppi;

select count(*) as periodi from membership_period;

commit;
