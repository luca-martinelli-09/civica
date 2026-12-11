-- Database di sviluppo `gestionale`: le fatture nascono in bozza (migrazione
-- 0018_bozze_delle_fatture). Le fatture già emesse restano documenti fiscali come sono. Si lancia
-- con un backup fatto prima e l'ok dell'utente:
--   docker exec -i gestionale-asd-laravel-db-1 psql -q -U app_owner -d gestionale -v ON_ERROR_STOP=1 < ops/dev-db-invoice-drafts.sql
-- Non registra la migrazione: dopo, `ops/cargo.sh run -- migrate --force --database owner` la rilancia (è idempotente) e la registra.
begin;
create table if not exists invoice_draft (
    tenant_id uuid not null default app_tenant(),
    id uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    organization_id uuid,
    person_id uuid,
    lines jsonb not null,
    tax_regime text,
    total_cents bigint not null,
    created_by_account_id uuid,
    created_at timestamp without time zone not null default (now() at time zone 'utc'),
    updated_at timestamp without time zone not null default (now() at time zone 'utc'),
    constraint invoice_draft_pkey primary key (tenant_id, id),
    constraint invoice_draft_tenant_id_fkey foreign key (tenant_id) references platform.tenant (id),
    constraint invoice_draft_tenant_id_legal_entity_id_fkey foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    constraint invoice_draft_tenant_id_organization_id_fkey foreign key (tenant_id, organization_id) references organization (tenant_id, id),
    constraint invoice_draft_tenant_id_person_id_fkey foreign key (tenant_id, person_id) references person (tenant_id, id),
    constraint invoice_draft_tenant_id_created_by_account_id_fkey foreign key (tenant_id, created_by_account_id) references account (tenant_id, id),
    constraint invoice_draft_party_check check (num_nonnulls(person_id, organization_id) = 1)
);
alter table invoice_draft enable row level security;
alter table invoice_draft force row level security;
drop policy if exists tenant_isolation on invoice_draft;
create policy tenant_isolation on invoice_draft
    using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
drop trigger if exists audit on invoice_draft;
create trigger audit after insert or delete or update on invoice_draft
    for each row execute function audit_row();
grant select, insert, update, delete on invoice_draft to app_user;
commit;
