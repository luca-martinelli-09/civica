-- Anagrafica unica, fase 4 (docs/superpowers/specs/2026-12-10-anagrafica-unica-design.md): spese,
-- preventivi, pratiche, fatture e foto sul soggetto. Spese, preventivi e pratiche hanno anche
-- person_id (in alternativa a organization_id, mai entrambe) e la colonna generata party_id con la
-- chiave verso party; il preventivo può non avere l'organizzazione. Le fatture ricordano il
-- soggetto destinatario (recipient_party_id). Le foto di persone e organizzazioni diventano la
-- raccolta `photo` del soggetto (media.model_type 'party'), cancellata con lui. Richiede le fasi 1 e 3.
--
-- Come si usa (solo con l'ok dell'utente, dopo ops/anagrafica-unica/backup.sh e una prova su una
-- copia), con i conteggi prima e dopo da ops/anagrafica-unica/conteggi.sql:
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase4.sql
-- Si torna indietro con ops/anagrafica-unica/fase4-ritorno.sql.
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
    if not exists (select 1 from information_schema.columns
                   where table_schema = 'public' and table_name = 'contact_point' and column_name = 'party_id') then
        raise exception 'manca contact_point.party_id: applicare prima la fase 3';
    end if;
    if exists (select 1 from information_schema.columns
               where table_schema = 'public' and table_name = 'expense' and column_name = 'person_id') then
        raise exception 'la fase 4 è già applicata';
    end if;
end $$;

-- spese: fornitore persona od organizzazione, al più uno dei due
alter table expense add column person_id uuid;
alter table expense add constraint expense_tenant_id_person_id_fkey foreign key (tenant_id, person_id) references person (tenant_id, id);
alter table expense add constraint expense_party_check check (num_nonnulls(person_id, organization_id) <= 1);
alter table expense add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table expense add constraint expense_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index expense_party_id on expense (tenant_id, party_id);

-- preventivi: intestati a una persona o a un'organizzazione, esattamente una
alter table estimate alter column organization_id drop not null;
alter table estimate add column person_id uuid;
alter table estimate add constraint estimate_tenant_id_person_id_fkey foreign key (tenant_id, person_id) references person (tenant_id, id);
alter table estimate add constraint estimate_party_check check (num_nonnulls(person_id, organization_id) = 1);
alter table estimate add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table estimate add constraint estimate_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index estimate_party_id on estimate (tenant_id, party_id);

-- pratiche: controparte persona od organizzazione, al più una
alter table practice add column person_id uuid;
alter table practice add constraint practice_tenant_id_person_id_fkey foreign key (tenant_id, person_id) references person (tenant_id, id);
alter table practice add constraint practice_party_check check (num_nonnulls(person_id, organization_id) <= 1);
alter table practice add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored;
alter table practice add constraint practice_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id);
create index practice_party_id on practice (tenant_id, party_id);

-- fatture: il destinatario in anagrafica; i documenti già emessi restano senza
alter table fiscal_document add column recipient_party_id uuid;
alter table fiscal_document add constraint fiscal_document_tenant_id_recipient_party_id_fkey foreign key (tenant_id, recipient_party_id) references party (tenant_id, id);

-- foto: la raccolta del soggetto. L'id del soggetto è quello della persona o dell'organizzazione,
-- quindi cambia solo model_type. Con FORCE RLS l'aggiornamento si fa ente per ente.
alter table media drop constraint media_collection_check;
do $$
declare t uuid;
begin
    for t in select id from platform.tenant loop
        perform set_config('app.tenant_id', t::text, true);
        update media set model_type = 'party'
        where model_type in ('person', 'organization') and collection = 'photo';
    end loop;
end $$;
alter table media add constraint media_collection_check check ((model_type, collection) in (('person_document', 'file'), ('asset', 'files'), ('expense', 'attachment'), ('task', 'files'), ('project', 'avatar'), ('party', 'photo')));
drop trigger media_owner_deleted on person;
drop trigger media_owner_deleted on organization;
create trigger media_owner_deleted after delete on party for each row execute function media_owner_deleted('party');

commit;
