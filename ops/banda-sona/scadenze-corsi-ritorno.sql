-- Annulla ops/banda-sona/scadenze-corsi.sql: rimette scadenza e anno di prima (salvati in
-- public.ops_banda_scadenze_corsi), poi elimina l'elenco.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/scadenze-corsi-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

update installment i set due_date = o.old_due_date
  from public.ops_banda_scadenze_corsi o where o.installment_id = i.id;
update charge c set fiscal_year = o.old_fiscal_year
  from public.ops_banda_scadenze_corsi o where o.charge_id = c.id;

select count(*) as rate_ripristinate from public.ops_banda_scadenze_corsi;

drop table public.ops_banda_scadenze_corsi;

commit;
