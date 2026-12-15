-- Ritorno della migrazione 0110 (prefisso delle ricevute) sul database di sviluppo.
-- Da lanciare come superutente: docker exec -i gestionale-asd-laravel-db-1 psql -U postgres -d gestionale < ops/annulla/0110-prefisso-ricevute.sql
-- Serve anche il codice di prima (commit precedente a fcec90a), che non usa `document_label`.
-- Si ferma se ci sono già documenti in una serie col prefisso: quelli resterebbero senza prefisso.
begin;
do $$ begin
    if exists (select 1 from fiscal_document where series not in ('', 'fe')) then
        raise exception 'ci sono documenti emessi con un prefisso: ritorno non sicuro';
    end if;
end $$;
delete from document_counter where series not in ('', 'fe');
alter table legal_entity drop constraint if exists legal_entity_receipt_prefix_check;
alter table legal_entity drop column if exists receipt_prefix;
drop function if exists document_label(text, integer, integer);
delete from migrations where migration like '0110_%';
commit;
-- Backup completo prima della migrazione: ~/backup/gestionale/gestionale-20261215-144954.dump
