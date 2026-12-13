-- Ritorno della migrazione 0080 (firme dei tutori sulle prenotazioni) sul database di sviluppo.
-- Da lanciare come superutente: docker exec -i gestionale-asd-laravel-db-1 psql -U postgres -d gestionale < ops/annulla/0080-firme-prenotazioni.sql
-- Fallisce (e non cambia nulla) se ci sono già firme su prenotazioni: vanno tolte prima, a mano.
begin;
alter table guardian_signature drop constraint guardian_signature_subject_table_check;
alter table guardian_signature add constraint guardian_signature_subject_table_check
    check (subject_table in ('enrollment', 'notice', 'issued_document', 'membership_application'));
delete from migrations where migration like '0080_%';
commit;
-- Backup completo prima della migrazione: ~/backup/gestionale/gestionale-20261213-091322.dump
