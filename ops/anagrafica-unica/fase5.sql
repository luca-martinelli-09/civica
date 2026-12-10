-- Anagrafica unica, fase 5 (docs/superpowers/specs/2026-12-10-anagrafica-unica-design.md): soci enti.
-- Domande di ammissione, rapporti associativi e addebiti possono essere di un'organizzazione:
-- person_id diventa facoltativa, accanto a organization_id (esattamente una delle due), con la
-- colonna generata party_id e la sua chiave verso party. Domanda e rapporto di un ente hanno il
-- rappresentante (representative_person_id), che vota e firma per lui. Le entità hanno
-- admits_entity_members (spenta): lo statuto ammette gli enti come soci (art. 35 c. 3 CTS), senza
-- controllo del limite. Un solo rapporto aperto per soggetto ed entità. Richiede le fasi 1, 3 e 4.
--
-- Come si usa (solo con l'ok dell'utente, dopo ops/anagrafica-unica/backup.sh e una prova su una
-- copia), con i conteggi prima e dopo da ops/anagrafica-unica/conteggi.sql:
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase5.sql
-- Si torna indietro con ops/anagrafica-unica/fase5-ritorno.sql.
\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
    if not exists (select 1 from information_schema.columns
                   where table_schema = 'public' and table_name = 'expense' and column_name = 'person_id') then
        raise exception 'manca expense.person_id: applicare prima la fase 4';
    end if;
    if exists (select 1 from information_schema.columns
               where table_schema = 'public' and table_name = 'membership' and column_name = 'party_id') then
        raise exception 'la fase 5 è già applicata';
    end if;
end $$;

alter table legal_entity add column admits_entity_members boolean not null default false;

-- rapporti associativi
alter table membership alter column person_id drop not null;
alter table membership add column organization_id uuid;
alter table membership add column representative_person_id uuid;
alter table membership add constraint membership_tenant_id_organization_id_fkey foreign key (tenant_id, organization_id) references organization (tenant_id, id);
alter table membership add constraint membership_tenant_id_representative_person_id_fkey foreign key (tenant_id, representative_person_id) references person (tenant_id, id);
alter table membership add constraint membership_party_check check (num_nonnulls(person_id, organization_id) = 1);
alter table membership add constraint membership_representative_check check ((organization_id is null) = (representative_person_id is null));
alter table membership add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table membership add constraint membership_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
drop index membership_active;
create unique index membership_active on membership (tenant_id, legal_entity_id, party_id) where (ended_on is null);

-- domande di ammissione
alter table membership_application alter column person_id drop not null;
alter table membership_application add column organization_id uuid;
alter table membership_application add column representative_person_id uuid;
alter table membership_application add constraint membership_application_tenant_id_organization_id_fkey foreign key (tenant_id, organization_id) references organization (tenant_id, id);
alter table membership_application add constraint membership_application_tenant_id_representative_person_id_fkey foreign key (tenant_id, representative_person_id) references person (tenant_id, id);
alter table membership_application add constraint membership_application_party_check check (num_nonnulls(person_id, organization_id) = 1);
alter table membership_application add constraint membership_application_representative_check check ((organization_id is null) = (representative_person_id is null));
alter table membership_application add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table membership_application add constraint membership_application_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index membership_application_party_id on membership_application (tenant_id, party_id);

-- addebiti
alter table charge alter column person_id drop not null;
alter table charge add column organization_id uuid;
alter table charge add constraint charge_tenant_id_organization_id_fkey foreign key (tenant_id, organization_id) references organization (tenant_id, id);
alter table charge add constraint charge_party_check check (num_nonnulls(person_id, organization_id) = 1);
alter table charge add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table charge add constraint charge_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index charge_party_id on charge (tenant_id, party_id);

commit;
