-- Porta un database costruito dalle migrazioni prima dei campi personalizzati «per persone e
-- organizzazioni» allo schema del branch, tenendo i dati: `custom_field_group.entity` ammette
-- anche `party` (il gruppo vale per entrambe).
--
-- Come si usa (solo con l'ok dell'utente, dopo un backup):
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/dev-db-party-fields.sql
-- Gira come `app_owner`, in una sola transazione; si può rilanciare.

\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;
alter table custom_field_group drop constraint if exists custom_field_group_entity_check;
alter table custom_field_group add constraint custom_field_group_entity_check
    check (entity in ('person', 'organization', 'party', 'relationship', 'asset'));
commit;
