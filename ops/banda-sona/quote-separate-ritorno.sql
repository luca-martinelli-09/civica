-- Annulla ops/banda-sona/quote-separate.sql: rimette la quota nel prezzo del «Corso …».
-- Il corso e la sua rata riprendono l'importo, l'incasso torna tutto sul corso, la quota torna
-- annullata come prima (quella ricreata si cancella) e il periodo torna «compreso nel corso».
-- Va lanciato prima del ritorno di quote-nel-corso (ordine inverso).
-- Uso: psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f ops/banda-sona/quote-separate-ritorno.sql

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

create temp table back on commit drop as
select r.* from public.ops_banda_quote_separate r
  join membership_period mp on mp.id = r.period_id and mp.charge_id = r.quota_id;

do $$
begin
    if exists (select 1 from public.ops_banda_quote_separate where period_id not in (select period_id from back)) then
        raise exception 'periodi cambiati dopo quote-separate.sql: ritorno fermo';
    end if;
end $$;

update membership_period mp set charge_id = null, enrollment_id = b.enrollment_id from back b where mp.id = b.period_id;

delete from payment_allocation pa using back b
 where pa.payment_id = b.payment_id and pa.installment_id = b.quota_installment_id;
insert into payment_allocation (payment_id, installment_id, amount_cents)
select payment_id, corso_installment_id, old_allocation_cents from back
on conflict (tenant_id, payment_id, installment_id) do update set amount_cents = excluded.amount_cents;

update installment i set amount_cents = i.amount_cents + b.amount_cents from back b where i.id = b.corso_installment_id;
update charge c set list_amount_cents = c.list_amount_cents + b.amount_cents from back b where c.id = b.corso_id;

update charge d set cancelled_at = b.old_cancelled_at, cancel_reason = b.old_cancel_reason, source = b.old_source,
       enrollment_id = b.old_enrollment_id, season_id = b.old_season_id, section_id = b.old_section_id
  from back b where d.id = b.quota_id and not b.quota_created;

delete from installment i using back b where i.charge_id = b.quota_id and b.quota_created;
delete from charge d using back b where d.id = b.quota_id and b.quota_created;

select count(*) as ripristinati, count(*) filter (where quota_created) as quote_cancellate from back;

drop table public.ops_banda_quote_separate;

select count(*) filter (where charge_id is not null) as con_addebito,
       count(*) filter (where charge_id is null and enrollment_id is not null) as nel_corso,
       count(*) filter (where charge_id is null and enrollment_id is null) as senza_quota
  from membership_period;

commit;
