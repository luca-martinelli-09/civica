-- Test del nucleo: eseguiti come app_user (il ruolo dell'API), dopo le migrazioni.
-- Ogni errore atteso è verificato per SQLSTATE; qualunque altra eccezione ferma lo script.
\set ON_ERROR_STOP on
\set QUIET on
\o /dev/null

create function pg_temp.expect_error(q text, expected text[]) returns void
    language plpgsql
    as $$
begin
    set constraints all immediate;  -- i vincoli differiti sui soldi devono scattare qui, non al commit
    execute q;
    raise exception using errcode = 'TESTF', message = format('nessun errore per: %s', q);
exception when others then
    if sqlstate = 'TESTF' or not (sqlstate = any (expected)) then
        raise exception 'atteso % per [%], ottenuto % (%)', expected, q, sqlstate, sqlerrm;
    end if;
end $$;

create function pg_temp.check(ok boolean, what text) returns void
    language plpgsql
    as $$
begin
    if ok is not true then raise exception 'FALLITO: %', what; end if;
end $$;

-- ── Senza ente impostato non si vede e non si scrive nulla ──
select set_config('app.tenant_id', '', false) \g /dev/null
select pg_temp.check(count(*) = 0, 'nessuna persona visibile senza ente') from person;
select pg_temp.expect_error($q$insert into person (first_name, last_name) values ('X', 'Y')$q$,
                            '{23502,42501}');

-- ── Ente A ──
select set_config('app.tenant_id', '00000000-0000-7000-8000-00000000000a', false) \g /dev/null

insert into legal_entity (code, name, legal_form, tax_code) values ('polisportiva', 'Polisportiva A', 'asd', '01234567890')
returning id as le_a \gset
insert into section (legal_entity_id, code, name_i18n) values (:'le_a', 'calcio', '{"it": "Calcio", "en": "Football"}')
returning id as sec_a \gset
insert into season (code, starts_on, ends_on) values ('2026/27', '2026-09-01', '2027-08-31')
returning id as sea_a \gset

insert into person (first_name, last_name, tax_code) values ('Anna', 'Rossi', 'RSSNNA80A41F205X')
returning id as parent_a \gset
insert into person (first_name, last_name, birth_date) values ('Luca', 'Rossi', '2015-03-02')
returning id as kid1_a \gset
insert into person (first_name, last_name, birth_date, birth_country) values ('Sara', 'Rossi', '2017-06-10', 'RO')
returning id as kid2_a \gset

insert into account (person_id, email) values (:'parent_a', 'anna@example.org');
select pg_temp.expect_error(format($q$insert into account (person_id, email) values (%L, 'ANNA@example.org')$q$, :'kid1_a'),
                            '{23505}');

-- Un genitore, due figli
insert into guardianship (guardian_id, ward_id) values (:'parent_a', :'kid1_a'), (:'parent_a', :'kid2_a');
select pg_temp.check(count(*) = 2, 'il genitore vede due figli') from guardianship where guardian_id = :'parent_a';

insert into offer (section_id, season_id, name_i18n, capacity)
values (:'sec_a', :'sea_a', '{"it": "Under 12"}', 20)
returning id as act_a \gset
insert into enrollment (offer_id, person_id) values (:'act_a', :'kid1_a') returning id as enr_a \gset
select pg_temp.expect_error(format('insert into enrollment (offer_id, person_id) values (%L, %L)', :'act_a', :'kid1_a'),
                            '{23505}');

-- Libro soci: un solo rapporto attivo per persona ed entità
insert into membership (legal_entity_id, person_id, member_number, category, admitted_on) values (:'le_a', :'parent_a', 1, 'ordinario', '2026-09-01');
select pg_temp.expect_error(format($q$insert into membership (legal_entity_id, person_id, member_number, category, admitted_on)
                                     values (%L, %L, 2, 'ordinario', '2026-10-01')$q$, :'le_a', :'parent_a'), '{23505}');
-- dai vecchi registri: basta l'anno di ammissione; senza giorno né anno no; anno e giorno coerenti
insert into person (first_name, last_name) values ('Socio', 'Storico') returning id as old_member \gset
insert into membership (legal_entity_id, person_id, member_number, category, admitted_year, member_since_year)
values (:'le_a', :'old_member', 3, 'ordinario', 1987, 1985);
select pg_temp.expect_error(format($q$insert into membership (legal_entity_id, person_id, member_number, category)
                                     values (%L, %L, 4, 'ordinario')$q$, :'le_a', :'old_member'), '{23514}');
select pg_temp.expect_error(format($q$update membership set admitted_on = '1990-05-01' where person_id = %L$q$,
                                   :'old_member'), '{23514}');

-- Soldi: retta 200 € in due rate da 100 €
insert into charge (legal_entity_id, section_id, person_id, enrollment_id, kind, description, list_amount_cents)
values (:'le_a', :'sec_a', :'kid1_a', :'enr_a', 'tuition', 'Retta Under 12 2026/27', 20000)
returning id as chg_a \gset
insert into installment (charge_id, seq, due_date, amount_cents) values (:'chg_a', 1, '2026-09-30', 10000)
returning id as rata1 \gset
insert into installment (charge_id, seq, due_date, amount_cents) values (:'chg_a', 2, '2027-01-31', 10000)
returning id as rata2 \gset

insert into payment (legal_entity_id, payer_person_id, method, amount_cents, status, received_on)
values (:'le_a', :'parent_a', 'bank_transfer', 15000, 'succeeded', '2026-09-20')
returning id as pay1 \gset
insert into payment_allocation (payment_id, installment_id, amount_cents)
values (:'pay1', :'rata1', 10000), (:'pay1', :'rata2', 5000);

select pg_temp.check(status = 'paid' and open_cents = 0, 'rata 1 pagata') from installment_status where id = :'rata1';
select pg_temp.check(paid_cents = 5000 and open_cents = 5000, 'rata 2 pagata a metà') from installment_status where id = :'rata2';

-- Pagamento allocato oltre il suo importo
insert into payment (legal_entity_id, method, amount_cents, status, received_on)
values (:'le_a', 'cash', 3000, 'succeeded', '2026-10-01') returning id as pay2 \gset
select pg_temp.expect_error(format('insert into payment_allocation (payment_id, installment_id, amount_cents) values (%L, %L, 4000)',
                                   :'pay2', :'rata2'), '{23514}');
-- Rata coperta oltre il dovuto (5.000 già allocati su 10.000)
insert into payment (legal_entity_id, method, amount_cents, status, received_on)
values (:'le_a', 'cash', 10000, 'succeeded', '2026-10-01') returning id as pay3 \gset
select pg_temp.expect_error(format('insert into payment_allocation (payment_id, installment_id, amount_cents) values (%L, %L, 6000)',
                                   :'pay3', :'rata2'), '{23514}');
-- Rimborso oltre l'importo non allocato
select pg_temp.expect_error(format($q$insert into refund (payment_id, amount_cents, refunded_on, reason)
                                     values (%L, 1, '2026-10-02', 'test')$q$, :'pay1'), '{23514}');
-- Un pagamento in attesa non conta come pagato
insert into payment (legal_entity_id, method, amount_cents, status) values (:'le_a', 'card', 5000, 'pending')
returning id as pay4 \gset
insert into payment_allocation (payment_id, installment_id, amount_cents) values (:'pay4', :'rata2', 5000);
select pg_temp.check(open_cents = 5000, 'pagamento pending non chiude la rata') from installment_status where id = :'rata2';
-- Se il pagamento con carta fallisce, la famiglia può ripagare la stessa rata
update payment set status = 'failed' where id = :'pay4';
insert into payment (legal_entity_id, method, amount_cents, status, received_on)
values (:'le_a', 'card', 5000, 'succeeded', '2026-10-03') returning id as pay5 \gset
insert into payment_allocation (payment_id, installment_id, amount_cents) values (:'pay5', :'rata2', 5000);
select pg_temp.check(status = 'paid', 'rata 2 pagata dopo il tentativo fallito') from installment_status where id = :'rata2';

-- Idempotenza webhook: stesso riferimento PSP due volte
insert into payment (legal_entity_id, method, amount_cents, provider, provider_ref) values (:'le_a', 'card', 100, 'stripe', 'pi_1');
select pg_temp.expect_error(format($q$insert into payment (legal_entity_id, method, amount_cents, provider, provider_ref)
                                     values (%L, 'card', 100, 'stripe', 'pi_1')$q$, :'le_a'), '{23505}');

-- Documenti fiscali: numerazione progressiva, immutabilità
select pg_temp.check(next_document_number(:'le_a', 'receipt', '', 2026::smallint) = 1, 'prima ricevuta = 1');
select pg_temp.check(next_document_number(:'le_a', 'receipt', '', 2026::smallint) = 2, 'seconda ricevuta = 2');
insert into fiscal_document (legal_entity_id, kind, year, number, issued_on, payment_id, issuer, recipient, lines, total_cents)
values (:'le_a', 'receipt', 2026, 2, '2026-09-20', :'pay1', '{}', '{}', '[]', 15000)
returning id as doc_a \gset
select pg_temp.expect_error(format('update fiscal_document set total_cents = 1 where id = %L', :'doc_a'), '{23000}');
select pg_temp.expect_error(format('delete from fiscal_document where id = %L', :'doc_a'), '{23000}');
update fiscal_document set pdf_key = 'a/ricevute/2026-2.pdf' where id = :'doc_a';
select pg_temp.check(pdf_key is not null, 'pdf_key aggiornabile') from fiscal_document where id = :'doc_a';

-- Consensi e audit: solo inserimenti
insert into notice (legal_entity_id, kind, version, locale, title, body)
values (:'le_a', 'privacy', '2026.1', 'it', 'Informativa', '…') returning id as not_a \gset
insert into consent (person_id, notice_id, granted, channel) values (:'kid1_a', :'not_a', true, 'online')
returning id as con_a \gset
select pg_temp.expect_error(format('update consent set granted = false where id = %L', :'con_a'), '{42501}');
insert into audit_log (action, entity) values ('create', 'person');
select pg_temp.expect_error('delete from audit_log', '{42501}');

-- ── Ente B ──
select set_config('app.tenant_id', '00000000-0000-7000-8000-00000000000b', false) \g /dev/null

select pg_temp.check(count(*) = 0, 'B non vede le persone di A') from person;
select pg_temp.check(count(*) = 0, 'B non vede i pagamenti di A') from payment;
select pg_temp.check(count(*) = 0, 'B non vede la vista rate di A') from installment_status;

-- Stesso CF dell'ente e stessa email in un altro ente: ammessi, sono dati separati
insert into legal_entity (code, name, legal_form, tax_code) values ('aps-b', 'APS B', 'aps', '01234567890') returning id as le_b \gset
insert into person (first_name, last_name) values ('Anna', 'Rossi') returning id as parent_b \gset
insert into account (person_id, email) values (:'parent_b', 'anna@example.org');

-- Scrivere una riga per conto di A
select pg_temp.expect_error($q$insert into person (tenant_id, first_name, last_name)
                              values ('00000000-0000-7000-8000-00000000000a', 'X', 'Y')$q$, '{42501}');
-- Riferire una riga di A da B (FK composita)
select pg_temp.expect_error(format('insert into enrollment (offer_id, person_id) values (%L, %L)', :'act_a', :'parent_b'),
                            '{23503}');
-- Modificare o cancellare righe di A
update person set first_name = 'Hack' where id = :'parent_a';
delete from guardianship where guardian_id = :'parent_a';
select set_config('app.tenant_id', '00000000-0000-7000-8000-00000000000a', false) \g /dev/null
select pg_temp.check(first_name = 'Anna', 'A non modificato da B') from person where id = :'parent_a';
select pg_temp.check(count(*) = 2, 'tutele di A intatte') from guardianship;

-- Contatori dei documenti separati per ente
select set_config('app.tenant_id', '00000000-0000-7000-8000-00000000000b', false) \g /dev/null
select pg_temp.check(next_document_number(:'le_b', 'receipt', '', 2026::smallint) = 1, 'B parte da 1');

\echo 'nucleo_test: tutti i controlli superati'
