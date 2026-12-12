-- Separa dal «Corso …» la quota associativa delle stagioni di banda-sona prima del 2025/26.
--
-- Fino al 2024/25 l'iscrizione al corso ha un solo addebito «Corso …» col prezzo pieno, quota
-- compresa; la «Quota associativa AAAA» fatta a mano è stata annullata all'import come doppione
-- (con il suo incasso annullato). Qui, per ogni periodo segnato «compreso nel corso»
-- (quote-nel-corso.sql), a totali invariati:
--   - la quota della stagione (persona + «AAAA» = anno d'inizio + 1) torna valida e va
--     sull'iscrizione; dei doppioni con la stessa etichetta (20 periodi, tutti da 500) si prende
--     il primo per anno fiscale, gli altri restano annullati; come nel 2025/26 (source 'enrollment', stessa stagione e sezione del corso);
--     se non c'è si ricrea con lo stesso importo (500, costante in tutte le quote importate);
--   - il «Corso …» e la sua rata calano dello stesso importo;
--   - l'incasso del corso (il primo per data che copra la quota da solo) cede quell'importo alla
--     rata della quota: stesse righe di pagamento, date, metodi e importi;
--   - il periodo prende la quota come addebito e lascia l'iscrizione.
-- Si saltano, e si contano: quota che servirebbe a due periodi, iscrizione con altri addebiti validi (già divisa),
-- più corsi nella stagione, corso non a una rata o non pagato per intero, corso che non supera la
-- quota, rettifiche o rimborsi, nessun incasso che copra la quota da solo, ricevute emesse.
--
-- Idempotente; annota tutto per il ritorno (quote-separate-ritorno.sql). Da lanciare dopo
-- quote-nel-corso.sql.
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-separate.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

do $$
begin
    if not exists (select 1 from information_schema.tables where table_name = 'ops_banda_quote_nel_corso') then
        raise exception 'prima va applicato quote-nel-corso.sql';
    end if;
end $$;

create table if not exists public.ops_banda_quote_separate (
    period_id uuid primary key,
    enrollment_id uuid not null,
    quota_id uuid not null,
    quota_installment_id uuid not null,
    quota_created boolean not null,
    old_cancelled_at timestamp,
    old_cancel_reason text,
    old_source text not null,
    old_enrollment_id uuid,
    old_season_id uuid,
    old_section_id uuid,
    corso_id uuid not null,
    corso_installment_id uuid not null,
    amount_cents bigint not null,
    payment_id uuid not null,
    old_allocation_cents bigint not null,
    changed_at timestamp not null default (now() at time zone 'utc')
);

-- i periodi ancora «compresi nel corso», col loro corso
create temp table cand on commit drop as
select mp.id as period_id, m.person_id, extract(year from mp.starts_on)::int + 1 as label,
       mp.enrollment_id, c.id as corso_id, c.season_id, c.section_id, c.legal_entity_id, c.fiscal_year,
       c.created_at, c.list_amount_cents as corso_cents
  from membership_period mp
  join membership m on m.tenant_id = mp.tenant_id and m.id = mp.membership_id
  join charge c on c.tenant_id = mp.tenant_id and c.enrollment_id = mp.enrollment_id
 where mp.charge_id is null
   and c.description like 'Corso%'
   and c.cancelled_at is null;

-- le quote annullate come doppione della stagione del periodo
create temp table dup on commit drop as
select k.period_id, d.id as quota_id, row_number() over (partition by k.period_id order by d.fiscal_year, d.id) as rank
  from cand k
  join charge d on d.person_id = k.person_id
 where d.cancel_reason like 'Doppione%'
   and d.description = 'Quota associativa ' || k.label
   and not exists (select 1 from membership_period o where o.charge_id = d.id);

create temp table verdict on commit drop as
select k.*, ci.id as corso_installment_id,
       dq.quota_id,
       pick.payment_id, pick.amount_cents as alloc_cents,
       case
         when (select count(*) from cand o where o.period_id = k.period_id) > 1 then 'piu_corsi'
         when (select count(*) from dup d2 where d2.quota_id = dq.quota_id) > 1 then 'quota_ambigua'
         when exists (select 1 from charge o where o.enrollment_id = k.enrollment_id and o.id <> k.corso_id and o.cancelled_at is null) then 'gia_divisa'
         when exists (select 1 from charge o where o.person_id = k.person_id and o.season_id = k.season_id and o.id <> k.corso_id
                        and o.description like 'Corso%' and o.cancelled_at is null) then 'piu_corsi'
         when k.corso_cents <= 500 then 'corso_sotto_quota'
         when (select count(*) from installment i where i.charge_id = k.corso_id and i.cancelled_at is null) <> 1
           or ci.amount_cents <> k.corso_cents
           or (select coalesce(sum(pa.amount_cents), 0) from payment_allocation pa
                 join payment p on p.id = pa.payment_id and p.status = 'succeeded'
                where pa.installment_id = ci.id) <> k.corso_cents then 'non_coperto'
         when exists (select 1 from charge_adjustment a where a.charge_id = k.corso_id) then 'rettifiche'
         when exists (select 1 from payment_allocation pa join refund r on r.payment_id = pa.payment_id
                       where pa.installment_id = ci.id) then 'rimborsi'
         when exists (select 1 from payment_allocation pa join fiscal_document f on f.payment_id = pa.payment_id
                       where pa.installment_id = ci.id) then 'ricevuta_emessa'
         when pick.payment_id is null then 'incasso_frazionato'
         when dq.quota_id is not null and (select list_amount_cents from charge where id = dq.quota_id) <> 500 then 'rata_quota'
         when dq.quota_id is not null
          and (select array_agg(i.amount_cents) from installment i
                where i.charge_id = dq.quota_id and i.cancelled_at is null) is distinct from array[500::bigint] then 'rata_quota'
         else 'ok'
       end as esito
  from cand k
  left join dup dq on dq.period_id = k.period_id and dq.rank = 1
  left join installment ci on ci.charge_id = k.corso_id and ci.cancelled_at is null
  left join lateral (
      select pa.payment_id, pa.amount_cents from payment_allocation pa
        join payment p on p.id = pa.payment_id and p.status = 'succeeded'
       where pa.installment_id = ci.id and pa.amount_cents >= 500
       order by p.received_on, p.id limit 1) pick on true;

-- le quote mancanti si ricreano come annullate, poi seguono la strada comune
create temp table fresh on commit drop as
select v.period_id, uuidv7() as quota_id
  from verdict v where v.esito = 'ok' and v.quota_id is null;

insert into charge (id, legal_entity_id, person_id, description, fiscal_year, list_amount_cents, created_at,
                    cancelled_at, cancel_reason, revenue_nature_code, source)
select f.quota_id, v.legal_entity_id, v.person_id, 'Quota associativa ' || v.label, v.fiscal_year, 500, v.created_at,
       (now() at time zone 'utc'), 'Ricreata da quote-separate.sql', 'membership_fee', 'manual'
  from fresh f join verdict v using (period_id);

insert into installment (charge_id, seq, due_date, amount_cents)
select f.quota_id, 1, ci.due_date, 500
  from fresh f join verdict v using (period_id) join installment ci on ci.id = v.corso_installment_id;

update verdict v set quota_id = f.quota_id from fresh f where f.period_id = v.period_id;

insert into public.ops_banda_quote_separate
      (period_id, enrollment_id, quota_id, quota_installment_id, quota_created, old_cancelled_at, old_cancel_reason,
       old_source, old_enrollment_id, old_season_id, old_section_id, corso_id, corso_installment_id, amount_cents,
       payment_id, old_allocation_cents)
select v.period_id, v.enrollment_id, d.id, qi.id, v.period_id in (select period_id from fresh), d.cancelled_at,
       d.cancel_reason, d.source, d.enrollment_id, d.season_id, d.section_id, v.corso_id, v.corso_installment_id,
       d.list_amount_cents, v.payment_id, v.alloc_cents
  from verdict v
  join charge d on d.id = v.quota_id
  join installment qi on qi.charge_id = d.id and qi.cancelled_at is null
 where v.esito = 'ok'
on conflict (period_id) do nothing;

create temp table todo on commit drop as
select r.* from public.ops_banda_quote_separate r
  join membership_period mp on mp.id = r.period_id
 where mp.charge_id is null;

update charge d set cancelled_at = null, cancel_reason = null, source = 'enrollment',
       enrollment_id = t.enrollment_id, season_id = c.season_id, section_id = c.section_id
  from todo t join charge c on c.id = t.corso_id
 where d.id = t.quota_id;

update charge c set list_amount_cents = c.list_amount_cents - t.amount_cents from todo t where c.id = t.corso_id;
update installment i set amount_cents = i.amount_cents - t.amount_cents from todo t where i.id = t.corso_installment_id;

delete from payment_allocation pa using todo t
 where pa.payment_id = t.payment_id and pa.installment_id = t.corso_installment_id
   and t.old_allocation_cents = t.amount_cents;
update payment_allocation pa set amount_cents = pa.amount_cents - t.amount_cents from todo t
 where pa.payment_id = t.payment_id and pa.installment_id = t.corso_installment_id
   and t.old_allocation_cents > t.amount_cents;
insert into payment_allocation (payment_id, installment_id, amount_cents)
select payment_id, quota_installment_id, amount_cents from todo;

update membership_period mp set charge_id = t.quota_id, enrollment_id = null from todo t where mp.id = t.period_id;

select count(*) as separati_ora, count(*) filter (where quota_created) as quote_ricreate,
       coalesce(sum(amount_cents), 0) / 100.0 as euro_spostati
  from todo;
select esito, count(*) from verdict group by 1 order by 1;
select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null and enrollment_id is not null) as nel_corso,
       count(*) filter (where charge_id is null and enrollment_id is null) as senza_quota
  from membership_period;

commit;
