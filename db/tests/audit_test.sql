-- Test dell'audit automatico e degli eventi di dominio, come app_user. Tutto in una transazione
-- annullata alla fine: non lascia righe agli altri test.
\set ON_ERROR_STOP on
\set QUIET on
\o /dev/null

create function pg_temp.check(ok boolean, what text) returns void
    language plpgsql
    as $$
begin
    if ok is not true then raise exception 'FALLITO: %', what; end if;
end $$;

create function pg_temp.expect_error(q text, expected text[]) returns void
    language plpgsql
    as $$
begin
    execute q;
    raise exception using errcode = 'TESTF', message = format('nessun errore per: %s', q);
exception when others then
    if sqlstate = 'TESTF' or not (sqlstate = any (expected)) then
        raise exception 'atteso % per [%], ottenuto % (%)', expected, q, sqlstate, sqlerrm;
    end if;
end $$;

begin;
select set_config('app.tenant_id', '00000000-0000-7000-8000-00000000000a', true) \g /dev/null
select set_config('app.account_id', '00000000-0000-7000-8000-0000000000c1', true) \g /dev/null
select set_config('app.operation_id', '00000000-0000-7000-8000-0000000000d1', true) \g /dev/null
select set_config('app.ip', '192.0.2.10', true) \g /dev/null

-- ── Inserimento ──
insert into person (first_name, last_name, email) values ('Marta', 'Bianchi', 'marta@esempio.it')
returning id as p \gset
select pg_temp.check(count(*) = 1, 'una riga create per la persona') from audit_log
 where entity = 'person' and entity_id = :'p' and action = 'create';
select pg_temp.check(after ->> 'first_name' = 'Marta' and before is null, 'create: after completo, before vuoto')
  from audit_log where entity_id = :'p' and action = 'create';
select pg_temp.check(account_id = '00000000-0000-7000-8000-0000000000c1'
                     and operation_id = '00000000-0000-7000-8000-0000000000d1'
                     and ip = '192.0.2.10', 'contesto della richiesta registrato')
  from audit_log where entity_id = :'p' and action = 'create';

-- ── Modifica: solo le colonne cambiate ──
update person set email = 'marta.b@esempio.it', city = 'Verona' where id = :'p';
select pg_temp.check(before = '{"email": "marta@esempio.it", "city": null}'::jsonb
                     and after = '{"email": "marta.b@esempio.it", "city": "Verona"}'::jsonb,
                     'update: solo i campi cambiati, prima e dopo')
  from audit_log where entity_id = :'p' and action = 'update';

-- Una modifica che non cambia nulla non lascia righe
update person set email = 'marta.b@esempio.it' where id = :'p';
select pg_temp.check(count(*) = 1, 'nessuna riga per una modifica senza cambiamenti')
  from audit_log where entity_id = :'p' and action = 'update';

-- ── Segreti oscurati, timestamp di uso esclusi ──
insert into account (person_id, email, password_hash, status) values (:'p', 'marta.b@esempio.it', 'segreto', 'active')
returning id as acc \gset
select pg_temp.check(after ->> 'password_hash' = '[redatto]' and after -> 'totp_secret_enc' = 'null',
                     'hash oscurato, segreto vuoto resta vuoto')
  from audit_log where entity_id = :'acc' and action = 'create';
update account set last_login_at = now() where id = :'acc';
select pg_temp.check(count(*) = 0, 'un accesso non è una modifica')
  from audit_log where entity_id = :'acc' and action = 'update';
update account set password_hash = 'altro' where id = :'acc';
select pg_temp.check(before = '{"password_hash": "[redatto]"}' and after = '{"password_hash": "[redatto]"}',
                     'il cambio password si vede, il valore no')
  from audit_log where entity_id = :'acc' and action = 'update';
select pg_temp.check(count(*) = 0, 'nessun valore segreto nel registro')
  from audit_log where before::text ~ '(segreto|altro)' or after::text ~ '(segreto|altro)';

-- ── Cancellazione: before completo ──
delete from account where id = :'acc';
select pg_temp.check(before ->> 'email' = 'marta.b@esempio.it' and after is null, 'delete: before completo')
  from audit_log where entity_id = :'acc' and action = 'delete';

-- ── Il registro non si modifica né si cancella ──
select pg_temp.expect_error('update audit_log set action = ''read''', '{42501}');
select pg_temp.expect_error('delete from audit_log', '{42501}');

-- ── Eventi di dominio ──
insert into domain_event (type, subject_table, subject_id, payload)
values ('person.created', 'person', :'p', '{"source": "test"}');
select pg_temp.check(account_id = '00000000-0000-7000-8000-0000000000c1'
                     and operation_id = '00000000-0000-7000-8000-0000000000d1', 'evento con account e operazione')
  from domain_event where subject_id = :'p';
select pg_temp.expect_error($q$insert into domain_event (type, subject_table) values ('Creato', 'person')$q$, '{23514}');
select pg_temp.expect_error('update domain_event set payload = ''{}''', '{42501}');

-- ── Isolamento: l'ente B non vede audit né eventi di A ──
select set_config('app.tenant_id', '00000000-0000-7000-8000-00000000000b', true) \g /dev/null
select pg_temp.check(count(*) = 0, 'audit di A invisibile a B') from audit_log;
select pg_temp.check(count(*) = 0, 'eventi di A invisibili a B') from domain_event;
select pg_temp.expect_error(format('insert into domain_event (tenant_id, type, subject_table) values (%L, ''x.y'', ''person'')',
                                   '00000000-0000-7000-8000-00000000000a'), '{42501}');
rollback;

\echo 'audit_test: tutti i controlli superati'
