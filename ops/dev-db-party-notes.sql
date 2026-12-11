-- Database di sviluppo `gestionale`: le note valgono anche per le organizzazioni (migrazione
-- 0017_note_del_soggetto). Si lancia con un backup fatto prima e l'ok dell'utente:
--   docker exec -i gestionale-asd-laravel-db-1 psql -q -U app_owner -d gestionale -v ON_ERROR_STOP=1 < ops/dev-db-party-notes.sql
-- Non registra la migrazione: dopo, `ops/cargo.sh run -- migrate --force --database owner` la rilancia (è idempotente) e la registra.
begin;
alter table person_note alter column person_id drop not null;
alter table person_note add column if not exists organization_id uuid;
alter table person_note drop constraint if exists person_note_tenant_id_organization_id_fkey;
alter table person_note add constraint person_note_tenant_id_organization_id_fkey
foreign key (tenant_id, organization_id) references organization (tenant_id, id) on delete cascade;
alter table person_note drop constraint if exists person_note_party_check;
alter table person_note add constraint person_note_party_check
check (num_nonnulls(person_id, organization_id) = 1);
alter table person_note add column if not exists party_id uuid
generated always as (coalesce(person_id, organization_id)) stored;
alter table person_note drop constraint if exists person_note_tenant_id_party_id_fkey;
alter table person_note add constraint person_note_tenant_id_party_id_fkey
foreign key (tenant_id, party_id) references party (tenant_id, id);
create index if not exists person_note_party on person_note (tenant_id, party_id, created_at desc);
commit;
