-- Porta un database costruito dalle migrazioni precedenti allo schema dei documenti come link,
-- tenendo i dati: serve al database di sviluppo `gestionale`, che ha dati veri.
--
-- Solo con un backup e l'ok di Luca (prima una prova su una copia del backup):
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/dev-db-document-links.sql
-- Gira come `app_owner`, in una sola transazione: un errore annulla tutto.
--
-- Cosa cambia (spec docs/superpowers/specs/2026-12-09-documenti-link-design.md): `person_document`
-- ha `link_url` (indirizzo https al posto del file) e `portal_hidden` (nascosto alla famiglia).

\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

alter table person_document add column link_url text;
alter table person_document add column portal_hidden boolean not null default false;
alter table person_document add constraint person_document_link_check
    check (link_url is null or (link_url ~ '^https://[^/?#[:space:]]+' and length(link_url) <= 2048));

commit;
