-- Porta un database costruito dalle migrazioni di main (prima di feat/tipi-di-consenso) allo schema
-- del branch, tenendo i dati. Serve al database di sviluppo `gestionale`, che non si ricostruisce
-- perché ha dati veri.
--
-- Come si usa (solo con l'ok dell'utente, dopo un backup e una prova su una copia del backup):
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/dev-db-consent-kinds.sql
-- Gira come `app_owner` (proprietario delle tabelle), in una sola transazione: un errore annulla
-- tutto. Si può rilanciare: la tabella si crea solo se manca, policy e trigger si ricreano uguali.
--
-- Cosa cambia (spec docs/superpowers/specs/2026-12-08-tipi-di-consenso-design.md):
-- - nasce `consent_kind` come in 0010 (colonne, vincoli) con RLS, FORCE e la policy
--   `tenant_isolation` come in 0011, il trigger `audit`, e i permessi di `app_user`;
-- - `notice_kind_check` si toglie da `notice`: i tipi ammessi sono quelli di `consent_kind` e i
--   cinque di sempre, controllati dall'applicazione.
-- Lo schema risulta identico a quello delle migrazioni (confronto con ops/schema-dump.sh).

\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
end $$;

-- 1. La tabella, come in 0010.
create table if not exists consent_kind (
    tenant_id uuid default app_tenant() not null,
    id uuid default uuidv7() not null,
    code text not null,
    name_i18n jsonb,
    required boolean not null,
    archived_at timestamp(6) without time zone,
    created_at timestamp(6) without time zone default (now() at time zone 'utc') not null,
    constraint consent_kind_pkey primary key (tenant_id, id),
    constraint consent_kind_tenant_id_fkey foreign key (tenant_id) references platform.tenant (id),
    constraint consent_kind_tenant_id_code_key unique (tenant_id, code),
    constraint consent_kind_code_check check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    constraint consent_kind_name_i18n_check check (name_i18n is null or i18n_ok(name_i18n)),
    constraint consent_kind_name_check check (name_i18n is not null
        or code in ('privacy', 'images', 'regulation', 'marketing', 'code_of_conduct'))
);

-- 2. RLS e policy, come in 0011.
alter table consent_kind enable row level security;
alter table consent_kind force row level security;
drop policy if exists tenant_isolation on consent_kind;
create policy tenant_isolation on consent_kind using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());

-- 3. Audit e permessi, come in 0011 (tutti i permessi: la tabella non è fra le eccezioni).
create or replace trigger audit after insert or delete or update on consent_kind for each row execute function audit_row();
grant select, insert, update, delete on consent_kind to app_user;

-- 4. Il vincolo sul tipo delle informative non c'è più.
alter table notice drop constraint if exists notice_kind_check;

commit;
