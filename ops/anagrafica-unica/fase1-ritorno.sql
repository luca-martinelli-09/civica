-- Annulla ops/anagrafica-unica/fase1.sql: toglie trigger, chiavi, colonne `party_kind` e la
-- tabella `party`. Persone e organizzazioni non cambiano (party ne è solo una copia).
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase1-ritorno.sql
\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
end $$;

drop trigger sync_party on person;
drop trigger sync_party_deleted on person;
drop trigger sync_party on organization;
drop trigger sync_party_deleted on organization;
drop function sync_party_from_person();
drop function sync_party_from_organization();
alter table person drop column party_kind;
alter table organization drop column party_kind;
drop table party;

commit;
