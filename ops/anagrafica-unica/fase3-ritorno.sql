-- Annulla ops/anagrafica-unica/fase3.sql: toglie le colonne generate (con chiavi e indici) e
-- rimette undo_operation di prima. I dati delle coppie di colonne non cambiano.
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/anagrafica-unica/fase3-ritorno.sql
\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
end $$;

alter table person_relation drop column related_party_id;
alter table contact_point drop column party_id;
alter table contact_log_party drop column party_id;
alter table task_contact drop column party_id;
alter table asset_loan drop column party_id;
alter table payment drop column payer_party_id;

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
            select string_agg(format('%I', k), ', ') into cols from jsonb_object_keys(r.before) k;
            execute format('update %I set (%s) = (select %s from jsonb_populate_record(null::%I, $1)) where id = $2',
                           r.entity, cols, cols, r.entity)
                using r.before, r.entity_id;
        elsif r.action = 'create' then
            execute format('delete from %I where id = $1', r.entity) using r.entity_id;
        else
            execute format('insert into %I select * from jsonb_populate_record(null::%I, $1)', r.entity, r.entity)
                using r.before;
        end if;
        n := n + 1;
    end loop;
    return n;
end $$;

commit;
