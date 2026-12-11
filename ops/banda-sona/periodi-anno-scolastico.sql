-- Riporta all'anno scolastico i periodi di tesseramento di banda-sona importati come anno solare.
--
-- Fino al 2025 la quota della banda seguiva l'anno scolastico: il vecchio gestionale segna
-- rinnovi e iscrizioni con «AnnoTesseramento» = anno d'inizio (eventi di ottobre e novembre),
-- e la quota «Quota associativa AAAA» si pagava nell'autunno di AAAA-1. L'importazione ha
-- invece scritto i periodi da gennaio a dicembre: per lo più 01/01/P – 31/12/(P+1), cioè i due
-- anni solari toccati dall'anno scolastico, a volte 01/01–31/12 di P. Regola (dalle note di Luca):
--   - periodo dell'anno P fino al 2024: 01/09/P – 31/08/(P+1);
--   - periodo del 2025, l'ultimo ad anno scolastico: 01/09/2025 – 31/12/2026, perché col
--     passaggio ad APS il 2026 è stato abbonato fino alla fine dell'anno solare;
--   - dal 2026 l'anno è solare: quei periodi restano come sono.
-- Lo stato dei soci lo ricalcola da sé il lavoro di ogni ora (membership::recompute_all).
--
-- Idempotente: tocca solo i periodi ancora da gennaio a dicembre iniziati fino al 2025, e annota le date
-- di prima per il ritorno (periodi-anno-scolastico-ritorno.sql).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/periodi-anno-scolastico.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

create table if not exists public.ops_banda_periodi_date (
    period_id uuid primary key,
    old_starts_on date not null,
    old_ends_on date not null,
    changed_at timestamp not null default (now() at time zone 'utc')
);

with target as (
    select mp.id, mp.starts_on, mp.ends_on, extract(year from mp.starts_on)::int as year
      from membership_period mp
     where to_char(mp.starts_on, 'MM-DD') = '01-01'
       and to_char(mp.ends_on, 'MM-DD') = '12-31'
       and extract(year from mp.ends_on) - extract(year from mp.starts_on) in (0, 1)
       and extract(year from mp.starts_on) <= 2025
       and not exists (select 1 from public.ops_banda_periodi_date d where d.period_id = mp.id)
),
saved as (
    insert into public.ops_banda_periodi_date (period_id, old_starts_on, old_ends_on)
    select id, starts_on, ends_on from target
    returning period_id
)
update membership_period mp
   set starts_on = make_date(t.year, 9, 1),
       ends_on = case when t.year = 2025 then date '2026-12-31' else make_date(t.year + 1, 8, 31) end
  from target t
 where mp.id = t.id and mp.id in (select period_id from saved);

select count(*) as periodi_spostati_in_tutto from public.ops_banda_periodi_date;
select to_char(starts_on, 'MM-DD') || ' → ' || to_char(ends_on, 'MM-DD') as intervallo, count(*)
  from membership_period group by 1 order by 2 desc;

commit;
