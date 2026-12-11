-- Annulla ops/banda-sona/divise.sql: toglie consegne, articoli, voci ed elenco delle taglie che lo
-- script ha inserito (annotati in public.ops_banda_divise) e rimette alla categoria «divise»
-- l'elenco delle varianti di prima. Non serve la fonte.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/divise-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

delete from asset_loan where id in (select row_id from public.ops_banda_divise where tbl = 'asset_loan');
delete from asset_stock where id in (select row_id from public.ops_banda_divise where tbl = 'asset_stock');
update asset_category c set variant_option_list_id = o.old_value
  from public.ops_banda_divise o where o.tbl = 'asset_category' and c.id = o.row_id;
delete from option_item where id in (select row_id from public.ops_banda_divise where tbl = 'option_item');
delete from option_list where id in (select row_id from public.ops_banda_divise where tbl = 'option_list');

drop table public.ops_banda_divise;

select (select count(*) from asset_loan) as consegne, (select count(*) from asset_stock) as articoli,
       (select count(*) from option_list) as elenchi,
       (select l.code from asset_category c left join option_list l on l.id = c.variant_option_list_id
         where c.code = 'divise') as varianti_divise;

commit;
