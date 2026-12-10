-- Anagrafica unica, fase 3 (docs/superpowers/specs/2026-12-10-anagrafica-unica-design.md): il
-- soggetto delle coppie di colonne «persona oppure organizzazione». Aggiunge su 6 tabelle una
-- colonna generata (party_id, related_party_id, payer_party_id) con la chiave verso party, e
-- aggiorna undo_operation perché non scriva le colonne generate. Richiede la fase 1.
--
-- Come si usa (solo con l'ok dell'utente, dopo ops/anagrafica-unica/backup.sh e una prova su una
-- copia), con i conteggi prima e dopo da ops/anagrafica-unica/conteggi.sql:
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase3.sql
-- Una colonna generata si calcola nella riscrittura della tabella, che non passa dalla RLS: nessun
-- riempimento a mano. Si torna indietro con ops/anagrafica-unica/fase3-ritorno.sql.
\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
    if to_regclass('public.party') is null then
        raise exception 'manca party: applicare prima la fase 1';
    end if;
end $$;

alter table person_relation add column related_party_id uuid generated always as (coalesce(related_person_id, related_organization_id)) stored;
alter table person_relation add constraint person_relation_tenant_id_related_party_id_fkey foreign key (tenant_id, related_party_id) references party (tenant_id, id);
create index person_relation_related_party_id on person_relation (tenant_id, related_party_id);
alter table contact_point add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table contact_point add constraint contact_point_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index contact_point_party_id on contact_point (tenant_id, party_id);
alter table contact_log_party add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table contact_log_party add constraint contact_log_party_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index contact_log_party_party_id on contact_log_party (tenant_id, party_id);
alter table task_contact add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table task_contact add constraint task_contact_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index task_contact_party_id on task_contact (tenant_id, party_id);
alter table asset_loan add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table asset_loan add constraint asset_loan_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index asset_loan_party_id on asset_loan (tenant_id, party_id);
alter table payment add column payer_party_id uuid generated always as (coalesce(payer_person_id, payer_organization_id)) stored;
alter table payment add constraint payment_tenant_id_payer_party_id_fkey foreign key (tenant_id, payer_party_id) references party (tenant_id, id);
create index payment_payer_party_id on payment (tenant_id, payer_party_id);

create or replace function undo_operation(op uuid) returns integer
    language plpgsql security definer set search_path = public, pg_temp
    as $$
declare
    r record;
    cols text;
    n integer := 0;
begin
    for r in select * from audit_log where operation_id = op and action in ('create', 'update', 'delete')
             order by at desc, id desc
    loop
        if r.action = 'update' then
            -- le colonne generate (es. party_id) si ricalcolano da sole
            select string_agg(format('%I', k), ', ') into cols from jsonb_object_keys(r.before) k
            where not exists (select 1 from information_schema.columns c
                              where c.table_schema = 'public' and c.table_name = r.entity
                                and c.column_name = k and c.is_generated = 'ALWAYS');
            if cols is null then
                continue;
            end if;
            execute format('update %I set (%s) = (select %s from jsonb_populate_record(null::%I, $1)) where id = $2',
                           r.entity, cols, cols, r.entity)
                using r.before, r.entity_id;
        elsif r.action = 'create' then
            execute format('delete from %I where id = $1', r.entity) using r.entity_id;
        else
            select string_agg(format('%I', c.column_name), ', ' order by c.ordinal_position) into cols
            from information_schema.columns c
            where c.table_schema = 'public' and c.table_name = r.entity and c.is_generated = 'NEVER';
            execute format('insert into %I (%s) select %s from jsonb_populate_record(null::%I, $1)',
                           r.entity, cols, cols, r.entity)
                using r.before;
        end if;
        n := n + 1;
    end loop;
    return n;
end $$;

commit;
