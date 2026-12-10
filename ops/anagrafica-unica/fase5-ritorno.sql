-- Ritorno dalla fase 5 dell'anagrafica unica (ops/anagrafica-unica/fase5.sql): toglie soci enti,
-- rappresentanti e party_id da domande, rapporti e addebiti, e l'impostazione delle entità.
--
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase5-ritorno.sql
-- Si ferma se nel frattempo è stata registrata una domanda, un rapporto o un addebito di
-- un'organizzazione: quei dati andrebbero persi, va deciso a mano cosa farne (o ripristinato il backup).
\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
    if not exists (select 1 from information_schema.columns
                   where table_schema = 'public' and table_name = 'membership' and column_name = 'party_id') then
        raise exception 'la fase 5 non è applicata';
    end if;
end $$;

-- con FORCE RLS il controllo si fa ente per ente
do $$
declare
    t uuid;
    n bigint;
begin
    for t in select id from platform.tenant loop
        perform set_config('app.tenant_id', t::text, true);
        select (select count(*) from membership where organization_id is not null)
             + (select count(*) from membership_application where organization_id is not null)
             + (select count(*) from charge where organization_id is not null) into n;
        if n > 0 then
            raise exception 'ente %: % domande, rapporti o addebiti di organizzazioni', t, n;
        end if;
    end loop;
end $$;

alter table charge drop column party_id;
alter table charge drop constraint charge_party_check;
alter table charge drop column organization_id;
alter table charge alter column person_id set not null;

alter table membership_application drop column party_id;
alter table membership_application drop constraint membership_application_party_check;
alter table membership_application drop constraint membership_application_representative_check;
alter table membership_application drop column organization_id;
alter table membership_application drop column representative_person_id;
alter table membership_application alter column person_id set not null;

drop index membership_active;
alter table membership drop column party_id;
alter table membership drop constraint membership_party_check;
alter table membership drop constraint membership_representative_check;
alter table membership drop column organization_id;
alter table membership drop column representative_person_id;
alter table membership alter column person_id set not null;
create unique index membership_active on membership (tenant_id, legal_entity_id, person_id) where (ended_on is null);

alter table legal_entity drop column admits_entity_members;

commit;
