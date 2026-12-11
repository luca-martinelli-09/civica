-- Database di sviluppo `gestionale`: gli invii per email di fatture, note di credito e preventivi
-- (migrazione 0019_invii_dei_documenti). Si lancia con un backup fatto prima e l'ok dell'utente:
--   docker exec -i gestionale-asd-laravel-db-1 psql -q -U app_owner -d gestionale -v ON_ERROR_STOP=1 < ops/dev-db-document-emails.sql
-- Non registra la migrazione: dopo, `ops/cargo.sh run -- migrate --force --database owner` la rilancia (è idempotente) e la registra.
begin;
create table if not exists document_email (
    tenant_id uuid not null default app_tenant(),
    id uuid not null default uuidv7(),
    fiscal_document_id uuid,
    estimate_id uuid,
    party_id uuid,
    document text not null,
    recipient text not null,
    subject text not null,
    message_id uuid,
    sent_by_account_id uuid,
    sent_at timestamp without time zone not null default (now() at time zone 'utc'),
    constraint document_email_pkey primary key (tenant_id, id),
    constraint document_email_tenant_id_fkey foreign key (tenant_id) references platform.tenant (id),
    constraint document_email_tenant_id_fiscal_document_id_fkey foreign key (tenant_id, fiscal_document_id) references fiscal_document (tenant_id, id),
    constraint document_email_tenant_id_estimate_id_fkey foreign key (tenant_id, estimate_id) references estimate (tenant_id, id),
    constraint document_email_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id),
    constraint document_email_tenant_id_message_id_fkey foreign key (tenant_id, message_id) references message (tenant_id, id),
    constraint document_email_tenant_id_sent_by_account_id_fkey foreign key (tenant_id, sent_by_account_id) references account (tenant_id, id),
    constraint document_email_document_check check (num_nonnulls(fiscal_document_id, estimate_id) = 1)
);
create index if not exists document_email_fiscal_document on document_email (tenant_id, fiscal_document_id);
create index if not exists document_email_estimate on document_email (tenant_id, estimate_id);
alter table document_email enable row level security;
alter table document_email force row level security;
drop policy if exists tenant_isolation on document_email;
create policy tenant_isolation on document_email
    using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
drop trigger if exists audit on document_email;
create trigger audit after insert or delete or update on document_email
    for each row execute function audit_row();
grant select, insert on document_email to app_user;
commit;
