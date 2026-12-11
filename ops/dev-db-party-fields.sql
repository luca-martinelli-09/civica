-- Lo stesso cambio della migrazione 0016_campi_per_entrambe, per allineare a mano un database
-- senza farla girare (di norma basta `migrate`). `custom_field_group.entity` ammette anche
-- `party`: il gruppo vale per persone e organizzazioni.
--
-- Come si usa (solo con l'ok dell'utente, dopo un backup):
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/dev-db-party-fields.sql
-- Gira come `app_owner`, in una sola transazione; si può rilanciare, anche prima o dopo la migrazione.

\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;
alter table custom_field_group drop constraint if exists custom_field_group_entity_check;
alter table custom_field_group add constraint custom_field_group_entity_check
    check (entity in ('person', 'organization', 'party', 'relationship', 'asset'));
commit;
