-- Ritorno della migrazione 0112 (prefisso delle fatture) sul database di sviluppo.
-- Da lanciare come superutente: docker exec -i gestionale-asd-laravel-db-1 psql -U postgres -d gestionale < ops/annulla/0112-prefisso-fatture.sql
-- Serve anche il codice di prima. Si ferma se ci sono già fatture in una serie col prefisso.
begin;
do $$ begin
    if exists (select 1 from fiscal_document where kind = 'invoice' and series <> '') then
        raise exception 'ci sono fatture emesse con un prefisso: ritorno non sicuro';
    end if;
end $$;
delete from document_counter where kind = 'invoice' and series <> '';
alter table legal_entity drop constraint if exists legal_entity_invoice_prefix_check;
alter table legal_entity drop column if exists invoice_prefix;
delete from migrations where migration like '0112_%';
commit;
