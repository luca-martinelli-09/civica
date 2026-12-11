-- Importa in banda-sona le divise consegnate ai soci nel vecchio gestionale (tabella Divise_Soci).
--
-- Gli strumenti della banda e i loro noleggi (StrumentiBanda, NoleggioStrumenti) nel dump sono
-- vuoti: dell'inventario restano solo le divise, una per socio, con modello, taglia, adulto o
-- bambino, cauzione versata e una nota. Diventano articoli a quantità della categoria «divise»:
--   - l'elenco «taglie-divise» (nuovo) ha una voce per modello e taglia, es. «gu2bt-44» = «GU2BT 44»,
--     con «-b» e «(bambino)» per le divise da bambino;
--   - la categoria «divise» passa a quell'elenco come varianti (oggi punta a «asset_conditions»,
--     che non sono taglie, e non ha articoli); il valore di prima si annota per il ritorno;
--   - un articolo per variante nella sezione «corpo-bandistico», senza ubicazione, con totale pari
--     alle divise consegnate (il magazzino non è noto: disponibile 0, da correggere a mano);
--   - una consegna aperta per socio, tipo «endowment» (dotazione), dalla data d'iscrizione nel
--     vecchio gestionale (quella della consegna non c'è), con la nota «Dal vecchio gestionale»,
--     «cauzione versata» se segnata e la nota originale. Nessun addebito di cauzione.
-- La persona si trova dal codice fiscale; le righe senza una persona sola restano fuori e si contano.
--
-- La fonte NON è nel repository (ha i codici fiscali): è un file generato dal dump MySQL che crea
-- la tabella temporanea fonte_divise; va eseguito nella stessa sessione, prima di questo:
--   python3 -I fonte.py ~/Scaricati/bandadiswjsql.sql > fonte-banda.sql
--   psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f fonte-banda.sql -f ops/banda-sona/divise.sql
--
-- Idempotente; annota in public.ops_banda_divise ciò che inserisce o cambia, per il ritorno
-- (divise-ritorno.sql).

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

do $$
begin
    if to_regclass('pg_temp.fonte_divise') is null then
        raise exception 'manca fonte_divise: lanciare prima, nella stessa sessione, il file generato (vedi in cima)';
    end if;
    if not exists (select 1 from asset_category where code = 'divise' and mode = 'stock')
       or not exists (select 1 from section where code = 'corpo-bandistico') then
        raise exception 'mancano la categoria «divise» a quantità o la sezione «corpo-bandistico»';
    end if;
end $$;

create table if not exists public.ops_banda_divise (
    tbl text not null,
    row_id uuid not null,
    old_value uuid,
    primary key (tbl, row_id)
);

create temp table righe on commit drop as
select f.*,
       lower(f.modello) || '-' || f.taglia || case when f.bimbo then '-b' else '' end as variant,
       f.modello || ' ' || f.taglia || case when f.bimbo then ' (bambino)' else '' end as label,
       (select min(p.id::text)::uuid from person p
         where upper(p.tax_code) = f.cod_fiscale and p.deleted_at is null and p.merged_into_person_id is null
        having count(*) = 1) as person_id
  from fonte_divise f;

with l as (
    insert into option_list (code, name_i18n) values ('taglie-divise', '{"it": "Taglie delle divise"}')
    on conflict (tenant_id, code) do nothing returning id
)
insert into public.ops_banda_divise (tbl, row_id) select 'option_list', id from l;

with i as (
    insert into option_item (option_list_id, code, label_i18n, sort)
    select (select id from option_list where code = 'taglie-divise'), v.variant, jsonb_build_object('it', v.label),
           row_number() over (order by v.variant)::int
      from (select distinct variant, label from righe where person_id is not null) v
    on conflict (tenant_id, option_list_id, code) do nothing returning id
)
insert into public.ops_banda_divise (tbl, row_id) select 'option_item', id from i;

-- la categoria cambia elenco una volta sola: il valore di prima resta quello della prima esecuzione
insert into public.ops_banda_divise (tbl, row_id, old_value)
select 'asset_category', id, variant_option_list_id from asset_category where code = 'divise'
on conflict do nothing;
update asset_category set variant_option_list_id = (select id from option_list where code = 'taglie-divise')
 where code = 'divise' and variant_option_list_id is distinct from (select id from option_list where code = 'taglie-divise');

with s as (
    insert into asset_stock (asset_category_id, section_id, variant, location, quantity_total)
    select (select id from asset_category where code = 'divise'), (select id from section where code = 'corpo-bandistico'),
           variant, '', count(*)
      from righe where person_id is not null group by variant
    on conflict (tenant_id, asset_category_id, section_id, variant, location) do nothing returning id
)
insert into public.ops_banda_divise (tbl, row_id) select 'asset_stock', id from s;

with c as (
    insert into asset_loan (asset_stock_id, quantity, person_id, kind, starts_on, note)
    select s.id, 1, r.person_id, 'endowment',
           coalesce(r.iscrizione::date, (now() at time zone 'Europe/Rome')::date),
           concat_ws(E'\n', 'Dal vecchio gestionale' || case when r.cauzione then ': cauzione versata' else '' end,
                     nullif(r.note, ''))
      from righe r
      join asset_stock s on s.variant = r.variant and s.location = ''
       and s.asset_category_id = (select id from asset_category where code = 'divise')
       and s.section_id = (select id from section where code = 'corpo-bandistico')
     where r.person_id is not null
       and not exists (select 1 from asset_loan l where l.person_id = r.person_id and l.asset_stock_id = s.id)
    returning id
)
insert into public.ops_banda_divise (tbl, row_id) select 'asset_loan', id from c;

select count(*) as righe_fonte,
       count(*) filter (where person_id is not null) as con_persona,
       count(*) filter (where person_id is null) as senza_persona,
       (select count(*) from asset_stock s join asset_category c on c.id = s.asset_category_id where c.code = 'divise') as articoli,
       (select count(*) from asset_loan l join asset_stock s on s.id = l.asset_stock_id
          join asset_category c on c.id = s.asset_category_id where c.code = 'divise' and l.returned_on is null) as consegne_aperte
  from righe;

select tbl, count(*) as annotati from public.ops_banda_divise group by tbl order by tbl;

commit;
