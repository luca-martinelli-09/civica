-- Toglie i periodi di tesseramento doppi di banda-sona, DOPO periodi-anno-scolastico.sql e gli
-- script delle quote.
--
-- Due casi, sullo stesso tesseramento (membership_id):
--   (a) periodi identici (stesso inizio e stessa fine): resta quello con una quota collegata
--       (charge_id o enrollment_id), altrimenti il più vecchio (created_at, id); gli altri si
--       eliminano. Se più di uno ha una quota collegata restano tutti e si segnalano.
--   (b) periodo 01/01/2026 – 31/12/2026 accanto al 2025/26 già esteso 01/09/2025 – 31/12/2026
--       (vedi periodi-anno-scolastico.sql), che lo copre per intero: senza quota collegata si
--       elimina, con una quota resta e si segnala (conteggio e quote in fondo, senza nomi).
-- Nessuna tabella ha una FK verso membership_period, quindi non c'è nulla da spostare; le
-- tabelle di servizio degli script precedenti (ops_banda_periodi_date, ops_banda_quote_*)
-- possono nominare i periodi eliminati: i loro ritorni vanno lanciati DOPO
-- periodi-doppi-ritorno.sql (ordine inverso), così ritrovano le righe.
-- Lo stato dei soci lo ricalcola da sé il lavoro di ogni ora (membership::recompute_all).
--
-- Idempotente; annota in public.ops_banda_periodi_doppi le righe intere eliminate, per il
-- ritorno esatto (periodi-doppi-ritorno.sql).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/periodi-doppi.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

create table if not exists public.ops_banda_periodi_doppi (
    period_id uuid primary key,
    motivo text not null,
    riga jsonb not null,
    deleted_at timestamp not null default (now() at time zone 'utc')
);

-- (a) periodi identici: si ordina mettendo prima quello con la quota, poi il più vecchio
create temp table doppi on commit drop as
select p.id,
       row_number() over w as rn,
       count(*) filter (where p.charge_id is not null or p.enrollment_id is not null) over w as collegati
  from membership_period p
window w as (partition by p.membership_id, p.starts_on, p.ends_on
             order by (p.charge_id is not null or p.enrollment_id is not null) desc, p.created_at, p.id);

with del as (
    delete from membership_period p
     using doppi d
     where p.id = d.id and d.rn > 1 and d.collegati <= 1
    returning p.*
)
insert into public.ops_banda_periodi_doppi (period_id, motivo, riga)
select del.id, 'identico', to_jsonb(del) from del;

-- (b) anno solare 2026 dentro il 2025/26 esteso, senza quota
with del as (
    delete from membership_period c
     where c.starts_on = date '2026-01-01' and c.ends_on = date '2026-12-31'
       and c.charge_id is null and c.enrollment_id is null
       and exists (select 1 from membership_period e
                    where e.membership_id = c.membership_id
                      and e.starts_on = date '2025-09-01' and e.ends_on = date '2026-12-31')
    returning c.*
)
insert into public.ops_banda_periodi_doppi (period_id, motivo, riga)
select del.id, 'anno-2026', to_jsonb(del) from del;

-- conteggi
select motivo, count(*) as eliminati_in_tutto from public.ops_banda_periodi_doppi group by 1 order by 1;

select count(*) as identici_segnalati_gruppi
  from (select 1 from membership_period
         group by membership_id, starts_on, ends_on
        having count(*) > 1) g;

select count(*) as anno_2026_segnalati,
       coalesce(ch.description, '(iscrizione)') as quota,
       ch.list_amount_cents / 100.0 as importo
  from membership_period c
  left join charge ch on ch.id = c.charge_id
 where c.starts_on = date '2026-01-01' and c.ends_on = date '2026-12-31'
   and exists (select 1 from membership_period e
                where e.membership_id = c.membership_id
                  and e.starts_on = date '2025-09-01' and e.ends_on = date '2026-12-31')
 group by 2, 3 order by 2, 3;

select count(*) as periodi from membership_period;

commit;
