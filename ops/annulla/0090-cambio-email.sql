-- Ritorno della migrazione 0090 (cambio dell'email di accesso) sul database di sviluppo.
-- Da lanciare come superutente: docker exec -i gestionale-asd-laravel-db-1 psql -U postgres -d gestionale < ops/annulla/0090-cambio-email.sql
-- Toglie anche le richieste di cambio email in attesa (token `email_change`).
begin;
delete from auth_token where purpose = 'email_change';
alter table auth_token drop constraint if exists auth_token_email_check;
alter table auth_token drop constraint auth_token_purpose_check;
alter table auth_token add constraint auth_token_purpose_check
    check (purpose in ('password_reset', 'magic_link', 'invite', 'login_2fa', 'handoff'));
alter table auth_token drop column email;
delete from migrations where migration like '0090_%';
commit;
-- Backup completo prima della migrazione: ~/backup/gestionale/gestionale-20261213-135119.dump
