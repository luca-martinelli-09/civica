-- Anagrafica unica, fase 1 (docs/superpowers/specs/2026-12-10-anagrafica-unica-design.md): porta
-- un database già migrato allo schema delle migrazioni di questo branch, tenendo i dati.
-- Aggiunge il soggetto `party`, lo riempie con gli id di persone e organizzazioni, e aggiunge
-- `party_kind`, le chiavi verso `party`, i trigger `sync_party` e la policy `reach` su `party`.
--
-- Come si usa (solo con l'ok dell'utente, dopo ops/anagrafica-unica/backup.sh e una prova su una
-- copia del backup), salvando i conteggi prima e dopo con ops/anagrafica-unica/conteggi.sql:
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase1.sql
-- Gira come `app_owner`, in una sola transazione. Per il riempimento toglie FORCE RLS a person,
-- organization e party e lo rimette subito; `party` non ha il trigger `audit` (è una copia).
-- Si torna indietro con ops/anagrafica-unica/fase1-ritorno.sql.
\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
    if to_regclass('public.party') is not null then
        raise exception 'party esiste già: la fase 1 è già applicata';
    end if;
end $$;

create table party (
    tenant_id uuid default app_tenant() not null,
    id uuid not null,
    kind text not null,
    display_name text not null,
    tax_code text,
    email text,
    phone text,
    created_at timestamp(6) default (now() at time zone 'utc') not null,
    archived_at timestamp(6),
    deleted_at timestamp(6),
    constraint party_pkey primary key (tenant_id, id),
    constraint party_tenant_id_id_kind_key unique (tenant_id, id, kind),
    constraint party_kind_check check (kind in ('person', 'organization')),
    constraint party_tenant_id_fkey foreign key (tenant_id) references platform.tenant (id)
);
create index party_display_name_trgm on party using gin (display_name gin_trgm_ops);
create index party_kind on party (tenant_id, kind);

alter table person no force row level security;
alter table organization no force row level security;

insert into party (tenant_id, id, kind, display_name, tax_code, email, phone, created_at,
                   archived_at, deleted_at)
select tenant_id, id, 'person', last_name || ' ' || first_name, tax_code, email, phone,
       created_at, archived_at, deleted_at
from person;
insert into party (tenant_id, id, kind, display_name, tax_code, email, phone, created_at)
select tenant_id, id, 'organization', name, tax_code, email, phone, created_at
from organization;

alter table person force row level security;
alter table organization force row level security;

alter table person add column party_kind text default 'person' not null;
alter table person add constraint person_party_kind_check check (party_kind = 'person');
alter table person add constraint person_party_fkey foreign key (tenant_id, id, party_kind)
    references party (tenant_id, id, kind);
alter table organization add column party_kind text default 'organization' not null;
alter table organization add constraint organization_party_kind_check
    check (party_kind = 'organization');
alter table organization add constraint organization_party_fkey
    foreign key (tenant_id, id, party_kind) references party (tenant_id, id, kind);

create function sync_party_from_person() returns trigger
    language plpgsql
    as $$
begin
    if tg_op = 'DELETE' then
        delete from party where tenant_id = old.tenant_id and id = old.id;
        return old;
    elsif tg_op = 'INSERT' then
        insert into party (tenant_id, id, kind, display_name, tax_code, email, phone, created_at,
                           archived_at, deleted_at)
        values (new.tenant_id, new.id, 'person', new.last_name || ' ' || new.first_name,
                new.tax_code, new.email, new.phone, new.created_at, new.archived_at, new.deleted_at);
    else
        update party set display_name = new.last_name || ' ' || new.first_name,
                         tax_code = new.tax_code, email = new.email, phone = new.phone,
                         archived_at = new.archived_at, deleted_at = new.deleted_at
        where tenant_id = new.tenant_id and id = new.id;
    end if;
    return new;
end $$;
create function sync_party_from_organization() returns trigger
    language plpgsql
    as $$
begin
    if tg_op = 'DELETE' then
        delete from party where tenant_id = old.tenant_id and id = old.id;
        return old;
    elsif tg_op = 'INSERT' then
        insert into party (tenant_id, id, kind, display_name, tax_code, email, phone, created_at)
        values (new.tenant_id, new.id, 'organization', new.name, new.tax_code, new.email,
                new.phone, new.created_at);
    else
        update party set display_name = new.name, tax_code = new.tax_code, email = new.email,
                         phone = new.phone
        where tenant_id = new.tenant_id and id = new.id;
    end if;
    return new;
end $$;
create trigger sync_party before insert or update on person for each row execute function sync_party_from_person();
create trigger sync_party_deleted after delete on person for each row execute function sync_party_from_person();
create trigger sync_party before insert or update on organization for each row execute function sync_party_from_organization();
create trigger sync_party_deleted after delete on organization for each row execute function sync_party_from_organization();

alter table party enable row level security;
alter table party force row level security;
create policy tenant_isolation on party using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
create policy reach on party as restrictive
    using (kind = 'organization' or app_visible(id))
    with check (kind = 'organization' or app_visible(id));
grant select, insert, update, delete on party to app_user;

do $$
declare persone bigint; organizzazioni bigint; soggetti bigint;
begin
    alter table person no force row level security;
    alter table organization no force row level security;
    alter table party no force row level security;
    select count(*) into persone from person;
    select count(*) into organizzazioni from organization;
    select count(*) into soggetti from party;
    alter table person force row level security;
    alter table organization force row level security;
    alter table party force row level security;
    if soggetti <> persone + organizzazioni then
        raise exception 'soggetti % <> persone % + organizzazioni %', soggetti, persone, organizzazioni;
    end if;
    raise notice 'party: % persone + % organizzazioni', persone, organizzazioni;
end $$;

commit;
