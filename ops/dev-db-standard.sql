-- Converte un database costruito dalle migrazioni di prima (main f67ed36) nello schema delle
-- migrazioni con lo schema builder (branch feat/standard-laravel-rust, 6/12/2026), tenendo i dati.
-- Serve al database di sviluppo `gestionale`, che non si ricostruisce perché ha dati veri.
--
-- Come si usa (solo con l'ok dell'utente, dopo un backup e una prova su una copia del backup):
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/dev-db-standard.sql
-- Gira come `app_owner` (proprietario delle tabelle), in una sola transazione: un errore annulla
-- tutto. Si può rilanciare: ogni passo guarda il tipo attuale della colonna e salta ciò che è già
-- convertito; vincoli, funzioni e vista si ricreano uguali.
--
-- Cosa cambia (spec docs/superpowers/specs/2026-12-06-standard-laravel-rust-design.md, §3 e §5):
-- - istanti `timestamptz` → `timestamp` con l'ora UTC (`col at time zone 'UTC'`); i default `now()`
--   diventano `(now() at time zone 'utc')`, quelli `current_date` il giorno italiano esplicito;
-- - `dtstart` (offer_schedule, assignment) è già `timestamp` in ora locale: non si tocca;
-- - array → `jsonb` (`to_jsonb`, anche `exdates`), con i loro controlli `jsonb_typeof`;
-- - intervalli → interi: `duration` → `duration_minutes` (assignment, offer_schedule),
--   `membership_type.duration` → `duration_months`, gli scarti di `membership_status_rule` →
--   `…_months` + `…_days`. Un valore che non sta nell'unità nuova (secondi, mesi in una durata,
--   ore in uno scarto) ferma lo script invece di perdersi;
-- - `tstzrange period` → `starts_at`/`ends_at` (space_closure, space_occupation), solo periodi
--   `[)` finiti; i vincoli di esclusione passano a `tsrange(starts_at, ends_at)`;
-- - `inet` → testo (`host(ip)`), e `app_ip()` restituisce testo;
-- - le 4 chiavi primarie `activity*_pkey` delle tabelle `offer*` prendono il nome predefinito;
-- - le funzioni `app_ip`, `app_reach`, `audit_row`, `merge_person_refs`, `prepaid_entry_expiry`,
--   `webhook_on_booking` come nelle migrazioni nuove; la vista `installment_status` si ricrea.
-- Le colonne nuove (`starts_at`/`ends_at`, `…_months`/`…_days`) finiscono in fondo alla tabella:
-- è l'unica differenza dallo schema creato da zero (confronto con ops/schema-dump.sh).
--
-- FORCE RLS e audit: una riscrittura di `alter column … type … using` non passa dalla RLS né dai
-- trigger, ma per la regola del progetto sui backfill (con FORCE RLS una query senza ente non
-- vede righe, e il trigger `audit` scriverebbe nel registro) lo script toglie FORCE e disattiva il
-- trigger `audit` su tutte le tabelle di `public` e `platform`, anche quelle solo lette, e li
-- rimette alla fine com'erano; un controllo finale lo verifica.
--
-- Il database `gestionale` ha differenze note che non vengono da questo piano: le tabelle
-- `public.session` e `platform.job` di prima di Laravel, la colonna `brand_asset.content_bytes`,
-- `path`/`data` nullable. Lo script non le tocca (le due tabelle sono escluse dalle conversioni
-- generiche) e non fallisce se ci sono; restano differenze nel confronto dello schema.
--
-- La tabella `migrations` non cambia: i nomi dei file delle migrazioni sono gli stessi, e dopo lo
-- script `migrate` non ha nulla da eseguire.

\set ON_ERROR_STOP on
set client_min_messages = warning;
begin;

do $$ begin
    if current_user <> 'app_owner' then
        raise exception 'lo script va eseguito come app_owner, non come %', current_user;
    end if;
end $$;

-- Il tipo attuale di una colonna (null se la colonna non c'è).
create function pg_temp.type_of(tbl text, col text) returns text language sql stable as $$
    select format_type(a.atttypid, a.atttypmod) from pg_attribute a
    where a.attrelid = to_regclass(tbl) and a.attname = col and a.attnum > 0 and not a.attisdropped
$$;

-- Le tabelle escluse dalle conversioni generiche: tabelle vecchie rimaste nel database di sviluppo.
create function pg_temp.drift(rel oid) returns boolean language sql stable as $$
    select rel in (coalesce(to_regclass('public.session'), 0), coalesce(to_regclass('platform.job'), 0))
$$;

-- Minuti interi di una durata: niente mesi (non hanno una lunghezza fissa) né secondi.
create function pg_temp.minutes(d interval) returns integer language plpgsql immutable as $$
begin
    if d is null then return null; end if;
    if extract(year from d) <> 0 or extract(month from d) <> 0 or extract(epoch from d)::numeric % 60 <> 0 then
        raise exception 'durata % non convertibile in minuti interi', d;
    end if;
    return (extract(epoch from d) / 60)::integer;
end $$;

-- Mesi di un intervallo che ha solo anni e mesi (la durata di una tessera).
create function pg_temp.months(d interval) returns integer language plpgsql immutable as $$
begin
    if d is null then return null; end if;
    if extract(day from d) <> 0 or date_trunc('day', d) <> d then
        raise exception 'durata % non convertibile in mesi interi', d;
    end if;
    return (extract(year from d) * 12 + extract(month from d))::integer;
end $$;

-- Uno scarto in mesi e giorni, senza ore (le regole di stato dei soci).
create function pg_temp.offset_part(d interval, part text) returns integer language plpgsql immutable as $$
begin
    if date_trunc('day', d) <> d then
        raise exception 'scarto % con ore non convertibile in mesi e giorni', d;
    end if;
    return case part when 'months' then extract(year from d) * 12 + extract(month from d)
                     else extract(day from d) end;
end $$;

-- Un estremo di un periodo `[)` finito, come istante UTC senza fuso.
create function pg_temp.bound(p tstzrange, upper_bound boolean) returns timestamp language plpgsql immutable as $$
begin
    if lower_inf(p) or upper_inf(p) or not lower_inc(p) or upper_inc(p) then
        raise exception 'periodo % non è un intervallo [) finito', p;
    end if;
    return case when upper_bound then upper(p) else lower(p) end at time zone 'UTC';
end $$;

-- 1. FORCE RLS e trigger `audit` spenti per tutta la conversione, rimessi alla fine (passo 9).
create temporary table forced as
    select c.oid::regclass as rel from pg_class c
    where c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace)
      and c.relkind = 'r' and c.relforcerowsecurity;
create temporary table audited as
    select t.tgrelid::regclass as rel from pg_trigger t
    join pg_class c on c.oid = t.tgrelid
    where t.tgname = 'audit' and not t.tgisinternal and t.tgenabled <> 'D'
      and c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace);
do $$ declare r record; begin
    for r in select rel from forced loop
        execute format('alter table %s no force row level security', r.rel);
    end loop;
    for r in select rel from audited loop
        execute format('alter table %s disable trigger audit', r.rel);
    end loop;
end $$;

-- 2. Via ciò che impedisce di cambiare i tipi: la vista, il vincolo di esclusione su
-- `tstzrange`, i controlli sugli array e sugli intervalli (si rimettono nuovi al passo 8).
drop view if exists installment_status;
-- il trigger `audit` di oauth_grant guarda `revoked_at` (update of): si ricrea dopo il passo 3
drop trigger if exists audit on oauth_grant;
alter table occurrence drop constraint if exists occurrence_tenant_id_staff_person_id_tstzrange_excl;
alter table platform.network_member drop constraint if exists network_member_shares_check;
alter table platform.tax_rule drop constraint if exists tax_rule_requires_registration_check;
alter table platform.tenant drop constraint if exists tenant_check,
    drop constraint if exists tenant_hidden_modules_check, drop constraint if exists tenant_locales_check;
alter table account drop constraint if exists account_home_widgets_check;
alter table api_key drop constraint if exists api_key_scopes_check;
alter table assignment drop constraint if exists assignment_duration_check;
alter table booking drop constraint if exists booking_tags_check;
alter table cash_account drop constraint if exists cash_account_methods_check;
alter table config_snapshot drop constraint if exists config_snapshot_sections_check;
alter table consistency_check drop constraint if exists consistency_check_enforce_on_check;
alter table custom_field_def drop constraint if exists custom_field_def_read_roles_check;
alter table document_type drop constraint if exists document_type_reminder_days_check;
alter table export_template drop constraint if exists export_template_check,
    drop constraint if exists export_template_columns_check, drop constraint if exists export_template_recipients_check;
alter table insurance_policy drop constraint if exists insurance_policy_covers_check;
alter table membership_type drop constraint if exists membership_type_categories_check,
    drop constraint if exists membership_type_duration_check, drop constraint if exists membership_type_minor_categories_check;
alter table oauth_client drop constraint if exists oauth_client_redirect_uris_check;
alter table offer_schedule drop constraint if exists activity_schedule_duration_check,
    drop constraint if exists offer_schedule_exdates_check;
alter table pass drop constraint if exists pass_space_ids_check;
alter table practice_type drop constraint if exists practice_type_states_check;
alter table space drop constraint if exists space_tags_check;
alter table space_closure drop constraint if exists space_closure_period_check;
alter table space_occupation drop constraint if exists space_occupation_period_check;
alter table space_rate drop constraint if exists space_rate_days_check;
alter table unit_type drop constraint if exists unit_type_modules_check;

-- 3. Istanti: ogni colonna `timestamptz` di `public` e `platform` diventa `timestamp` UTC, una
-- riscrittura per tabella; il default perde il fuso (`now()` → `(now() at time zone 'utc')`).
do $$ declare r record; begin
    for r in
        select a.attrelid::regclass as rel,
               string_agg(format('alter column %I type timestamp using %I at time zone ''UTC''', a.attname, a.attname), ', ') as alters,
               string_agg(format('alter column %I set default %s', a.attname,
                                 replace(pg_get_expr(d.adbin, d.adrelid), 'now()', '(now() at time zone ''utc'')')), ', ')
                   filter (where d.adbin is not null) as defaults
        from pg_attribute a
        join pg_class c on c.oid = a.attrelid
        left join pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum
        where a.atttypid = 'timestamptz'::regtype and a.attnum > 0 and not a.attisdropped
          and c.relkind = 'r' and c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace)
          and not pg_temp.drift(c.oid)
        group by a.attrelid
    loop
        execute format('alter table %s %s', r.rel, r.alters);
        if r.defaults is not null then
            execute format('alter table %s %s', r.rel, r.defaults);
        end if;
    end loop;
end $$;

create trigger audit
    after insert or delete or update of revoked_at
    on oauth_grant
    for each row
    execute function audit_row();
alter table oauth_grant disable trigger audit;

-- Il giorno di default è quello italiano, scritto per esteso (la sessione resta in UTC).
do $$ declare r record; begin
    for r in
        select d.adrelid::regclass as rel, a.attname
        from pg_attrdef d
        join pg_attribute a on a.attrelid = d.adrelid and a.attnum = d.adnum
        join pg_class c on c.oid = d.adrelid
        where pg_get_expr(d.adbin, d.adrelid) = 'CURRENT_DATE'
          and c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace)
          and not pg_temp.drift(c.oid)
    loop
        execute format('alter table %s alter column %I set default ((now() at time zone ''Europe/Rome'')::date)', r.rel, r.attname);
    end loop;
end $$;

-- 4. Array → jsonb (`to_jsonb`), col default convertito allo stesso modo ('{it}' → '["it"]').
do $$ declare r record; def jsonb; begin
    for r in
        select a.attrelid::regclass as rel, a.attname, pg_get_expr(d.adbin, d.adrelid) as old_default
        from pg_attribute a
        join pg_class c on c.oid = a.attrelid
        join pg_type t on t.oid = a.atttypid
        left join pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum
        where t.typcategory = 'A' and a.attnum > 0 and not a.attisdropped
          and c.relkind = 'r' and c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace)
          and not pg_temp.drift(c.oid)
    loop
        execute format('alter table %s alter column %I drop default, alter column %I type jsonb using to_jsonb(%I)',
                       r.rel, r.attname, r.attname, r.attname);
        if r.old_default is not null then
            execute format('select to_jsonb(%s)', r.old_default) into def;
            execute format('alter table %s alter column %I set default %L::jsonb', r.rel, r.attname, def::text);
        end if;
    end loop;
end $$;

-- 5. Intervalli → interi con l'unità nel nome.
do $$ begin
    if pg_temp.type_of('assignment', 'duration') = 'interval' then
        alter table assignment rename column duration to duration_minutes;
        alter table assignment alter column duration_minutes type integer using pg_temp.minutes(duration_minutes);
    end if;
    if pg_temp.type_of('offer_schedule', 'duration') = 'interval' then
        alter table offer_schedule rename column duration to duration_minutes;
        alter table offer_schedule alter column duration_minutes type integer using pg_temp.minutes(duration_minutes);
        -- PostgreSQL 18 dà un nome al not null, che la rinomina della colonna non cambia
        alter table offer_schedule rename constraint offer_schedule_duration_not_null to offer_schedule_duration_minutes_not_null;
    end if;
    if pg_temp.type_of('membership_type', 'duration') = 'interval' then
        alter table membership_type rename column duration to duration_months;
        alter table membership_type alter column duration_months drop default,
            alter column duration_months type integer using pg_temp.months(duration_months),
            alter column duration_months set default 12;
        alter table membership_type rename constraint membership_type_duration_not_null to membership_type_duration_months_not_null;
    end if;
    -- gli scarti delle regole: due colonne per ognuno, calcolate dalla riga nella riscrittura
    if pg_temp.type_of('membership_status_rule', 'start_offset') = 'interval' then
        alter table membership_status_rule
            add column start_offset_months integer not null default 0,
            add column start_offset_days integer not null default 0,
            add column end_offset_months integer not null default 0,
            add column end_offset_days integer not null default 0;
        alter table membership_status_rule
            alter column start_offset_months type integer using pg_temp.offset_part(start_offset, 'months'),
            alter column start_offset_days type integer using pg_temp.offset_part(start_offset, 'days'),
            alter column end_offset_months type integer using pg_temp.offset_part(end_offset, 'months'),
            alter column end_offset_days type integer using pg_temp.offset_part(end_offset, 'days');
        alter table membership_status_rule drop column start_offset, drop column end_offset;
    end if;
end $$;

-- 6. Periodi → `starts_at`/`ends_at` (il vincolo di esclusione su `period` sparisce con la colonna).
do $$ declare tbl text; begin
    foreach tbl in array array['space_closure', 'space_occupation'] loop
        if pg_temp.type_of(tbl, 'period') = 'tstzrange' then
            execute format('alter table %I add column starts_at timestamp, add column ends_at timestamp', tbl);
            execute format('alter table %I alter column starts_at type timestamp using pg_temp.bound(period, false),
                            alter column ends_at type timestamp using pg_temp.bound(period, true)', tbl);
            execute format('alter table %I alter column starts_at set not null, alter column ends_at set not null,
                            drop column period', tbl);
        end if;
    end loop;
end $$;

-- 7. IP come testo; `app_ip()` cambia tipo, quindi si ricrea (è il default di login_attempt.ip).
alter table login_attempt alter column ip drop default;
do $$ declare r record; begin
    for r in
        select a.attrelid::regclass as rel, a.attname
        from pg_attribute a join pg_class c on c.oid = a.attrelid
        where a.atttypid = 'inet'::regtype and a.attnum > 0 and not a.attisdropped
          and c.relkind = 'r' and c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace)
          and not pg_temp.drift(c.oid)
    loop
        execute format('alter table %s alter column %I type text using host(%I)', r.rel, r.attname, r.attname);
    end loop;
end $$;
drop function if exists public.app_ip();
create or replace function public.app_ip() RETURNS text
    LANGUAGE sql STABLE
    AS $$ select nullif(current_setting('app.ip', true), '') $$;
alter table login_attempt alter column ip set default app_ip();

-- 8. Chiavi primarie col nome predefinito del builder (era `activity*` prima della rinomina in `offer`).
do $$ declare r record; begin
    for r in select * from (values ('offer', 'activity_pkey', 'offer_pkey'),
                                   ('offer_price', 'activity_price_pkey', 'offer_price_pkey'),
                                   ('offer_schedule', 'activity_schedule_pkey', 'offer_schedule_pkey'),
                                   ('offer_staff', 'activity_staff_pkey', 'offer_staff_pkey')) v(tbl, old_name, new_name)
    loop
        if exists (select 1 from pg_constraint where conrelid = r.tbl::regclass and conname = r.old_name) then
            execute format('alter table %I rename constraint %I to %I', r.tbl, r.old_name, r.new_name);
        end if;
    end loop;
end $$;

-- Le funzioni cambiate, come nelle migrazioni nuove (stessa firma: proprietario e grant restano).
create or replace function public.app_reach() RETURNS text
    LANGUAGE sql STABLE
    AS $$
    with me as (
        select a.id, a.person_id from account a
        where a.id = nullif(current_setting('app.account_id', true), '')::uuid),
    live as (
        select r.reach, ra.section_id, ra.standing_group_id
        from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
        where ra.account_id = (select id from me)
          and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)),
    sections as (select section_id from live where reach = 'section'),
    own_offers as (
        select offer_id from offer_staff where person_id = (select person_id from me)
        union select offer_id from offer_teacher where person_id = (select person_id from me)),
    own_groups as (
        select standing_group_id from standing_group_membership
        where person_id = (select person_id from me) and (valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date)),
    reached as (
        select e.person_id from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
        where o.section_id in (select section_id from sections)
        union select s.person_id from offer_staff s join offer o on o.tenant_id = s.tenant_id and o.id = s.offer_id
        where o.section_id in (select section_id from sections)
        union select t.person_id from offer_teacher t join offer o on o.tenant_id = t.tenant_id and o.id = t.offer_id
        where o.section_id in (select section_id from sections)
        union select m.person_id from standing_group_membership m
        join standing_group g on g.tenant_id = m.tenant_id and g.id = m.standing_group_id
        where g.section_id in (select section_id from sections)
        union select person_id from person_relationship where section_id in (select section_id from sections)
        union select person_id from engagement where section_id in (select section_id from sections)
        union select person_id from standing_group_membership
        where standing_group_id in (select standing_group_id from live where reach = 'group')
        union select e.person_id from enrollment e
        where exists (select 1 from live where reach = 'own') and e.offer_id in (select offer_id from own_offers)
        union select e.person_id from assignment a join enrollment e on e.tenant_id = a.tenant_id and e.id = a.enrollment_id
        where exists (select 1 from live where reach = 'own') and a.staff_person_id = (select person_id from me)
        union select person_id from standing_group_membership
        where exists (select 1 from live where reach = 'own') and standing_group_id in (select standing_group_id from own_groups)),
    base as (
        select person_id from reached
        union select person_id from me
        -- chi ha inserito lui: altrimenti una persona appena creata sparirebbe prima dell'iscrizione
        union select entity_id from audit_log
        where entity = 'person' and action = 'create' and account_id = (select id from me))
    select case
        when not exists (select 1 from live) or exists (select 1 from live where reach = 'all') then null
        else (select coalesce(array_agg(distinct x), '{}')::text from (
            select person_id as x from base
            union select g.guardian_id from guardianship g where g.ward_id in (select person_id from base)
            union select g.ward_id from guardianship g where g.guardian_id = (select person_id from me)) v
            where x is not null)
    end
$$;

create or replace function public.audit_row() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
declare
    full_row jsonb := case when tg_op = 'DELETE' then to_jsonb(old) else to_jsonb(new) end;
    old_row jsonb := case when tg_op <> 'INSERT' then to_jsonb(old) - '{last_login_at,last_seen_at}'::text[] end;
    new_row jsonb := case when tg_op <> 'DELETE' then to_jsonb(new) - '{last_login_at,last_seen_at}'::text[] end;
begin
    if tg_op = 'UPDATE' then
        -- prima e dopo delle sole colonne cambiate: bastano per sapere che cosa è successo e per annullarlo
        select jsonb_object_agg(o.key, o.value), jsonb_object_agg(o.key, new_row -> o.key)
          into old_row, new_row
          from jsonb_each(old_row) o
         where o.value is distinct from new_row -> o.key;
        if old_row is null then
            return null;
        end if;
    end if;
    insert into audit_log (tenant_id, account_id, operator_id, operation_id, ip, action, entity, entity_id, before, after)
    values ((full_row ->> 'tenant_id')::uuid,
            app_setting_uuid('app.account_id'),
            app_setting_uuid('app.operator_id'),
            app_setting_uuid('app.operation_id'),
            nullif(current_setting('app.ip', true), ''),
            case tg_op when 'INSERT' then 'create' when 'UPDATE' then 'update' else 'delete' end,
            tg_table_name,
            (full_row ->> 'id')::uuid,
            audit_redact(old_row),
            audit_redact(new_row));
    return null;
end $$;

create or replace function public.merge_person_refs(kept uuid, merged uuid) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path TO 'public', 'pg_temp'
    AS $_$
declare
    fk record;
    r record;
begin
    if exists (select 1 from account where person_id = kept)
       and exists (select 1 from account where person_id = merged) then
        raise exception using errcode = 'P0001', message = 'merge.both_accounts';
    end if;
    update guardianship g set valid_to = greatest((now() at time zone 'Europe/Rome')::date, g.valid_from), end_reason = 'other'
     where g.valid_to is null
       and ((g.guardian_id = merged and (g.ward_id = kept or exists (
                 select 1 from guardianship k where k.valid_to is null and k.guardian_id = kept and k.ward_id = g.ward_id)))
         or (g.ward_id = merged and (g.guardian_id = kept or exists (
                 select 1 from guardianship k where k.valid_to is null and k.ward_id = kept and k.guardian_id = g.guardian_id))));
    update standing_group_membership g set valid_to = greatest((now() at time zone 'Europe/Rome')::date, g.valid_from)
     where g.person_id = merged and g.valid_to is null
       and exists (select 1 from standing_group_membership k where k.person_id = kept and k.valid_to is null
                     and k.standing_group_id = g.standing_group_id);
    update enrollment e set status = 'withdrawn', withdrawn_at = (now() at time zone 'utc'), withdrawal_reason = 'merge', ended_on = (now() at time zone 'Europe/Rome')::date
     where e.person_id = merged and e.status not in ('withdrawn', 'transferred', 'rejected')
       and exists (select 1 from enrollment k where k.person_id = kept and k.offer_id = e.offer_id
                     and k.status not in ('withdrawn', 'transferred', 'rejected'));
    update membership m set ended_on = greatest((now() at time zone 'Europe/Rome')::date, m.admitted_on), end_reason = 'merge'
     where m.person_id = merged and m.ended_on is null
       and exists (select 1 from membership k where k.person_id = kept and k.ended_on is null
                     and k.legal_entity_id = m.legal_entity_id);
    -- un conto credito per entità: i movimenti del doppione passano al conto di chi resta
    update prepaid_entry e set prepaid_account_id = k.id
      from prepaid_account m join prepaid_account k on k.tenant_id = m.tenant_id and k.person_id = kept
                                                   and k.legal_entity_id = m.legal_entity_id
     where m.person_id = merged and e.tenant_id = m.tenant_id and e.prepaid_account_id = m.id;
    delete from prepaid_account m
     where m.person_id = merged
       and exists (select 1 from prepaid_account k where k.person_id = kept and k.legal_entity_id = m.legal_entity_id);
    -- Riga per riga: dove chi resta ha già la stessa riga (presenza alla stessa lezione, preferenza
    -- della stessa categoria, convocazione alla stessa adunanza…) quella del doppione si toglie.
    for fk in
        select c.conrelid::regclass::text as tab, a.attname as col
        from pg_constraint c
        join pg_attribute a on a.attrelid = c.conrelid and a.attnum = c.conkey[2]
        where c.contype = 'f' and c.confrelid = 'person'::regclass and array_length(c.conkey, 1) = 2
          and c.conrelid::regclass::text not in ('message', 'person', 'person_merge', 'person_not_duplicate')
    loop
        for r in execute format('select ctid from %I where %I = $1', fk.tab, fk.col) using merged loop
            begin
                execute format('update %I set %I = $1 where ctid = $2', fk.tab, fk.col) using kept, r.ctid;
            exception when unique_violation then
                execute format('delete from %I where ctid = $1', fk.tab) using r.ctid;
            end;
        end loop;
    end loop;
end $_$;


ALTER FUNCTION public.merge_person_refs(kept uuid, merged uuid) OWNER TO app_owner;

--
-- Name: next_document_number(uuid, text, text, smallint); Type: FUNCTION; Schema: public; Owner: app_owner
--

create or replace function public.next_document_number(p_legal_entity uuid, p_kind text, p_series text, p_year smallint) RETURNS integer
    LANGUAGE sql
    AS $$
insert into document_counter (legal_entity_id, kind, series, year, last_number)
values (p_legal_entity, p_kind, p_series, p_year, 1)
on conflict (tenant_id, legal_entity_id, kind, series, year)
    do update set last_number = document_counter.last_number + 1
returning last_number
$$;

create or replace function public.prepaid_entry_expiry() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
begin
    if new.amount_cents > 0 and new.expires_on is null then
        select ((new.at at time zone 'UTC') at time zone 'Europe/Rome')::date + make_interval(months => e.credit_validity_months)
          into new.expires_on
          from prepaid_account a join legal_entity e on e.tenant_id = a.tenant_id and e.id = a.legal_entity_id
         where a.tenant_id = new.tenant_id and a.id = new.prepaid_account_id;
    end if;
    return new;
end $$;

create or replace function public.webhook_on_booking() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
declare
    -- gli istanti col fuso (UTC), per chi riceve il webhook
    payload jsonb := jsonb_build_object('id', new.id, 'space_id', new.space_id, 'starts_at', new.starts_at at time zone 'UTC',
                                        'ends_at', new.ends_at at time zone 'UTC', 'status', new.status, 'tags', to_jsonb(new.tags))
                     || coalesce((select jsonb_build_object('space_code', s.code, 'space_kind', s.kind,
                                                            'space_tags', to_jsonb(s.tags))
                                  from space s where s.tenant_id = new.tenant_id and s.id = new.space_id), '{}');
    s webhook_subscription;
    d webhook_delivery;
    due timestamp;
begin
    if tg_op = 'INSERT' then
        insert into domain_event (tenant_id, type, subject_table, subject_id, payload)
        values (new.tenant_id, 'booking.created', 'booking', new.id, payload);
    elsif new.status = 'cancelled' and old.status <> 'cancelled' then
        insert into domain_event (tenant_id, type, subject_table, subject_id, payload)
        values (new.tenant_id, 'booking.cancelled', 'booking', new.id, payload);
    elsif (new.starts_at, new.ends_at, new.space_id, new.status, new.tags) is distinct from
          (old.starts_at, old.ends_at, old.space_id, old.status, old.tags) then
        insert into domain_event (tenant_id, type, subject_table, subject_id, payload)
        values (new.tenant_id, 'booking.updated', 'booking', new.id, payload);
    end if;
    for s in select * from webhook_subscription
             where tenant_id = new.tenant_id and active and event_type = 'booking.time' loop
        due := case s.anchor when 'end' then new.ends_at else new.starts_at end
               + make_interval(mins => s.offset_minutes);
        if new.status in ('held', 'pending', 'confirmed') and payload @> s.filters then
            -- nuova, o riprogrammata se l'orario è cambiato (anche dopo un invio)
            insert into webhook_delivery (tenant_id, subscription_id, event_key, event_type, scheduled_at, payload)
            values (new.tenant_id, s.id, new.id::text, 'booking.time', due, payload)
            on conflict (tenant_id, subscription_id, event_key) do update
                set scheduled_at = excluded.scheduled_at, payload = excluded.payload, status = 'pending',
                    attempts = 0, error = null
                where webhook_delivery.scheduled_at <> excluded.scheduled_at
                   or webhook_delivery.status = 'cancelled'
            returning * into d;
            if d.id is not null then
                perform webhook_enqueue(d);
            end if;
            d := null;
        else
            update webhook_delivery set status = 'cancelled'
             where tenant_id = new.tenant_id and subscription_id = s.id and event_key = new.id::text
               and status = 'pending';
        end if;
    end loop;
    return null;
end $$;

-- I controlli sui tipi nuovi (tolti al passo 2).
alter table platform.network_member add constraint network_member_shares_check
    check (jsonb_typeof(shares) = 'array' and shares <@ '["members", "enrollments", "revenue"]'::jsonb);
alter table platform.tax_rule add constraint tax_rule_requires_registration_check
    check (jsonb_typeof(requires_registration) = 'array');
alter table platform.tenant add constraint tenant_check check (locales @> jsonb_build_array(default_locale)),
    add constraint tenant_hidden_modules_check check (jsonb_typeof(hidden_modules) = 'array'),
    add constraint tenant_locales_check check (jsonb_typeof(locales) = 'array');
alter table account add constraint account_home_widgets_check check (jsonb_typeof(home_widgets) = 'array');
alter table api_key add constraint api_key_scopes_check
    check (jsonb_typeof(scopes) = 'array' and scopes <> '[]'::jsonb and scopes <@ '["enrollments.read", "offers.read"]'::jsonb);
alter table assignment add constraint assignment_duration_check check (duration_minutes > 0);
alter table booking add constraint booking_tags_check check (jsonb_typeof(tags) = 'array');
alter table cash_account add constraint cash_account_methods_check check (jsonb_typeof(methods) = 'array');
alter table config_snapshot add constraint config_snapshot_sections_check check (jsonb_typeof(sections) = 'array');
alter table consistency_check add constraint consistency_check_enforce_on_check
    check (jsonb_typeof(enforce_on) = 'array'
           and enforce_on <@ '["enrollment", "attendance", "booking", "payment", "refund", "register", "document"]'::jsonb);
alter table custom_field_def add constraint custom_field_def_read_roles_check check (jsonb_typeof(read_roles) = 'array');
alter table document_type add constraint document_type_reminder_days_check check (jsonb_typeof(reminder_days) = 'array');
alter table export_template
    add constraint export_template_check check (schedule_day is null or (recipients <> '[]'::jsonb and origin is not null)),
    add constraint export_template_columns_check check (jsonb_typeof(columns) = 'array' and columns <> '[]'::jsonb),
    add constraint export_template_recipients_check check (jsonb_typeof(recipients) = 'array');
alter table insurance_policy add constraint insurance_policy_covers_check
    check (jsonb_typeof(covers) = 'array' and covers <@ '["volunteers", "members", "activities", "third_party"]'::jsonb);
alter table membership_type
    add constraint membership_type_categories_check check (jsonb_typeof(categories) = 'array'),
    add constraint membership_type_duration_check check (duration_months > 0),
    add constraint membership_type_minor_categories_check check (jsonb_typeof(minor_categories) = 'array');
alter table oauth_client add constraint oauth_client_redirect_uris_check check (
    case when jsonb_typeof(redirect_uris) = 'array'
         then jsonb_array_length(redirect_uris) >= 1 and jsonb_array_length(redirect_uris) <= 10
         else false end);
alter table offer_schedule add constraint activity_schedule_duration_check check (duration_minutes > 0),
    add constraint offer_schedule_exdates_check check (jsonb_typeof(exdates) = 'array');
alter table pass add constraint pass_space_ids_check check (jsonb_typeof(space_ids) = 'array');
alter table practice_type add constraint practice_type_states_check check (jsonb_typeof(states) = 'array' and states <> '[]'::jsonb);
alter table space add constraint space_tags_check check (jsonb_typeof(tags) = 'array');
alter table space_closure add constraint space_closure_period_check check (starts_at < ends_at);
alter table space_occupation add constraint space_occupation_period_check check (starts_at < ends_at);
alter table space_rate add constraint space_rate_days_check check (jsonb_typeof(days) = 'array');
alter table unit_type add constraint unit_type_modules_check check (jsonb_typeof(modules) = 'array');

-- I vincoli di esclusione su `tsrange` (0006, 0007): niente spazio occupato due volte, niente
-- insegnante in due lezioni attive nello stesso momento.
alter table space_occupation drop constraint if exists space_occupation_tenant_id_space_id_period_excl;
alter table space_occupation add constraint space_occupation_tenant_id_space_id_period_excl exclude using gist (tenant_id with =, space_id with =, tsrange(starts_at, ends_at) with &&);
alter table occurrence add constraint occurrence_tenant_id_staff_person_id_tstzrange_excl exclude using gist (tenant_id with =, staff_person_id with =, tsrange(starts_at, ends_at) with &&) where (((staff_person_id is not null) and active));

-- La vista delle rate (0005) e il suo grant (0011).
create view installment_status with (security_invoker=true) as
 select i.tenant_id,
    i.id,
    i.charge_id,
    c.person_id,
    c.section_id,
    i.seq,
    i.due_date,
    i.amount_cents,
    coalesce(sum(pa.amount_cents) filter (where p.status = 'succeeded'), 0::numeric) as paid_cents,
    i.amount_cents::numeric - coalesce(sum(pa.amount_cents) filter (where p.status = 'succeeded'), 0::numeric) as open_cents,
        case
            when coalesce(sum(pa.amount_cents) filter (where p.status = 'succeeded'), 0::numeric) >= i.amount_cents::numeric then 'paid'
            when i.due_date < (now() at time zone 'Europe/Rome')::date then 'overdue'
            else 'open'
        end as status
   from installment i
     join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id and c.cancelled_at is null
     left join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
     left join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
  group by i.tenant_id, i.id, c.person_id, c.section_id;
grant select, insert, update, delete on installment_status to app_user;

-- 9. FORCE RLS e trigger `audit` di nuovo come prima.
do $$ declare r record; begin
    for r in select rel from forced loop
        execute format('alter table %s force row level security', r.rel);
    end loop;
    for r in select rel from audited loop
        execute format('alter table %s enable trigger audit', r.rel);
    end loop;
end $$;

-- 10. Controlli finali: nessun tipo vecchio fuori dalle tabelle escluse, FORCE e audit rimessi.
do $$ declare left_over text; begin
    select string_agg(format('%s.%s %s', a.attrelid::regclass, a.attname, format_type(a.atttypid, a.atttypmod)), ', ')
    into left_over
    from pg_attribute a join pg_class c on c.oid = a.attrelid join pg_type t on t.oid = a.atttypid
    where a.attnum > 0 and not a.attisdropped and c.relkind = 'r'
      and c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace) and not pg_temp.drift(c.oid)
      and (t.typcategory = 'A' or a.atttypid in ('timestamptz'::regtype, 'interval'::regtype, 'inet'::regtype, 'tstzrange'::regtype));
    if left_over is not null then
        raise exception 'colonne ancora da convertire: %', left_over;
    end if;
    if exists (select 1 from forced f join pg_class c on c.oid = f.rel where not c.relforcerowsecurity)
       or exists (select 1 from audited a join pg_trigger t on t.tgrelid = a.rel and t.tgname = 'audit' where t.tgenabled = 'D') then
        raise exception 'FORCE RLS o trigger audit non rimessi';
    end if;
end $$;

commit;
