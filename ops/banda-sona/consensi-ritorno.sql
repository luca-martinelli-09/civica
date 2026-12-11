-- Annulla ops/banda-sona/consensi.sql: toglie i consensi, le informative «vecchio-gestionale» e
-- i tipi di consenso che lo script ha inserito (annotati in public.ops_banda_consensi), nell'ordine
-- inverso. Non serve la fonte.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/consensi-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

delete from consent where id in (select row_id from public.ops_banda_consensi where tbl = 'consent');
delete from notice where id in (select row_id from public.ops_banda_consensi where tbl = 'notice');
delete from consent_kind where id in (select row_id from public.ops_banda_consensi where tbl = 'consent_kind');

drop table public.ops_banda_consensi;

select (select count(*) from consent) as consensi, (select count(*) from notice) as informative,
       (select count(*) from consent_kind) as tipi;

commit;
