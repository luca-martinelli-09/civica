-- Ritorno dalla fase 4 dell'anagrafica unica (ops/anagrafica-unica/fase4.sql): toglie person_id e
-- party_id da spese, preventivi e pratiche, recipient_party_id dalle fatture, e riporta le foto
-- sulle raccolte di persona e organizzazione.
--
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase4-ritorno.sql
-- Si ferma se nel frattempo è stata registrata una spesa, un preventivo o una pratica intestati a
-- una persona: quei dati andrebbero persi, va deciso a mano cosa farne (o ripristinato il backup).
\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
    if not exists (select 1 from information_schema.columns
                   where table_schema = 'public' and table_name = 'expense' and column_name = 'person_id') then
        raise exception 'la fase 4 non è applicata';
    end if;
end $$;

-- con FORCE RLS il controllo e l'aggiornamento delle foto si fanno ente per ente
alter table media drop constraint media_collection_check;
do $$
declare
    t uuid;
    n bigint;
begin
    for t in select id from platform.tenant loop
        perform set_config('app.tenant_id', t::text, true);
        select (select count(*) from expense where person_id is not null)
             + (select count(*) from estimate where person_id is not null)
             + (select count(*) from practice where person_id is not null) into n;
        if n > 0 then
            raise exception 'ente %: % spese, preventivi o pratiche intestati a una persona', t, n;
        end if;
        update media m set model_type = p.kind
        from party p
        where m.model_type = 'party' and m.collection = 'photo' and p.tenant_id = m.tenant_id and p.id = m.model_id;
    end loop;
end $$;
alter table media add constraint media_collection_check check ((model_type, collection) in (('person_document', 'file'), ('asset', 'files'), ('expense', 'attachment'), ('task', 'files'), ('project', 'avatar'), ('person', 'photo'), ('organization', 'photo')));
drop trigger media_owner_deleted on party;
create trigger media_owner_deleted after delete on person for each row execute function media_owner_deleted('person');
create trigger media_owner_deleted after delete on organization for each row execute function media_owner_deleted('organization');

alter table fiscal_document drop column recipient_party_id;

alter table practice drop column party_id;
alter table practice drop constraint practice_party_check;
alter table practice drop column person_id;

alter table estimate drop column party_id;
alter table estimate drop constraint estimate_party_check;
alter table estimate drop column person_id;
alter table estimate alter column organization_id set not null;

alter table expense drop column party_id;
alter table expense drop constraint expense_party_check;
alter table expense drop column person_id;

commit;
