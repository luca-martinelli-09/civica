-- Converte un database costruito dalle migrazioni di main (dopo feat/standard-laravel-rust) nello
-- schema del branch feat/media, tenendo i dati. Serve al database di sviluppo `gestionale`, che non
-- si ricostruisce perché ha dati veri.
--
-- ATTENZIONE: la pulizia notturna (`media::sweep`, lanciata da `schedule:work`, cioè da
-- `ops/dev.sh`, dopo le 02:30) cancella ogni file in `storage/app/private/enti/<ente>/<disco>` che
-- la tabella `media` del SUO database non elenca, e tutti i database di sviluppo condividono quella
-- cartella. Su una copia di `gestionale` (stessi enti, banda-sona) non lanciare mai `ops/dev.sh` né
-- `schedule:work`, a meno che la copia non abbia una sua cartella dei file: toglierebbe i file
-- caricati nel `gestionale` vero dopo la copia.
--
-- Come si usa (solo con l'ok dell'utente, dopo un backup e una prova su una copia del backup):
--   psql postgres://app_owner:…@127.0.0.1:5434/<database> -v ON_ERROR_STOP=1 -f ops/dev-db-media.sql
-- Gira come `app_owner` (proprietario delle tabelle), in una sola transazione: un errore annulla
-- tutto. Si può rilanciare: la tabella `media`, gli indici e le colonne nuove si creano solo se
-- mancano, policy, funzione, trigger e vincoli si ricreano uguali, la copia si fa solo se le
-- tabelle vecchie ci sono ancora.
--
-- Cosa cambia (spec docs/superpowers/specs/2026-12-07-avatar-e-foto-design.md):
-- - nasce `media` come in 0010 (colonne, vincoli, `media_tenant_id_model_idx`, l'indice unico
--   parziale `media_single_key`, la funzione e i trigger `media_owner_deleted` sulle sette tabelle
--   dei proprietari) con RLS `tenant_isolation` e FORCE come in 0011, fuori dall'audit, con tutti
--   i permessi per `app_user`;
-- - le righe di `person_document_file`, `asset_file`, `task_file` passano in `media` con lo stesso
--   `id`, `path`, `size_bytes`, `sha256` (dove c'era), `encrypted`, chi e quando; quelle di
--   `expense_attachment` (senza `id`) con un `id` nuovo, dimensione e impronta nulle (nulla è anche l'impronta dei file di beni e cose da fare, che le tabelle vecchie non avevano) e `created_at`
--   di adesso; `custom_properties` è `{}`. Poi le quattro tabelle si tolgono;
-- - `project.color`, `project.icon` e il vincolo `project_color_check` (0008). Le due colonne
--   finiscono in fondo alla tabella: è l'unica differenza dallo schema creato da zero (confronto
--   con ops/schema-dump.sh).
--
-- Precondizione: i byte di ogni file sono già sul disco. Nel database di sviluppo le tabelle vecchie
-- possono avere ancora la colonna `bytea` `data` e righe con `path` nullo: in quel caso lo script si
-- ferma e va prima lanciato `ops/cargo.sh run -- files:from-database` con il codice di main (su
-- feat/media il comando non conosce più queste tabelle), poi di nuovo questo script.
--
-- FORCE RLS e audit: per la regola del progetto sui backfill (con FORCE RLS una query senza ente
-- non vede righe, e il trigger `audit` scriverebbe nel registro) lo script toglie FORCE e disattiva
-- il trigger `audit` su tutte le tabelle di `public` e `platform`, anche quelle solo lette, e li
-- rimette alla fine com'erano (`media` con FORCE); un controllo finale lo verifica.
--
-- Il database `gestionale` ha differenze note che non vengono da questo piano (vedi
-- ops/dev-db-standard.sql: `public.session`, `platform.job`, `brand_asset.content_bytes`, `path`/
-- `data` nullable): lo script non le tocca; quelle delle quattro tabelle spariscono con le tabelle.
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

-- 1. FORCE RLS e trigger `audit` spenti per tutta la conversione, rimessi alla fine (passo 6).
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

-- 2. Precondizione: nessun file con i byte ancora nel database (letta senza FORCE, quindi di tutti gli enti).
do $$ declare tbl text; n bigint; begin
    foreach tbl in array array['person_document_file', 'asset_file', 'task_file', 'expense_attachment'] loop
        if to_regclass(tbl) is not null then
            execute format('select count(*) from %I where path is null', tbl) into n;
            if n > 0 then
                raise exception '%: % righe con path nullo (byte ancora nella colonna data): lanciare prima files:from-database con il codice di main', tbl, n;
            end if;
        end if;
    end loop;
end $$;

-- 3. La tabella `media`, come in 0010 e 0011.
create table if not exists media (
    tenant_id uuid default app_tenant() not null,
    id uuid default uuidv7() not null,
    model_type text not null,
    model_id uuid not null,
    collection text not null,
    file_name text not null,
    content_type text not null,
    size_bytes integer,
    sha256 text,
    encrypted boolean default false not null,
    custom_properties jsonb default '{}'::jsonb not null,
    path text not null,
    uploaded_by_account_id uuid,
    created_at timestamp(6) without time zone default (now() at time zone 'utc') not null,
    constraint media_pkey primary key (tenant_id, id),
    constraint media_tenant_id_fkey foreign key (tenant_id) references platform.tenant (id),
    constraint media_tenant_id_uploaded_by_account_id_fkey
        foreign key (tenant_id, uploaded_by_account_id) references account (tenant_id, id),
    constraint media_collection_check check ((model_type, collection) in (('person_document', 'file'),
        ('asset', 'files'), ('expense', 'attachment'), ('task', 'files'), ('project', 'avatar'),
        ('person', 'photo'), ('organization', 'photo'))),
    constraint media_file_name_check check ((length(file_name) >= 1) and (length(file_name) <= 200)),
    constraint media_size_bytes_check check ((size_bytes is null) or (size_bytes > 0)),
    constraint media_custom_properties_check check (jsonb_typeof(custom_properties) = 'object')
);
create index if not exists media_tenant_id_model_idx on media (tenant_id, model_type, model_id, collection);
create unique index if not exists media_single_key on media (tenant_id, model_type, model_id, collection)
    where (collection <> 'files');
alter table media enable row level security;
drop policy if exists tenant_isolation on media;
create policy tenant_isolation on media using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
grant select, insert, update, delete on media to app_user;
-- al primo giro `media` non era fra le tabelle con FORCE: la rimette il passo 6
insert into forced select 'media'::regclass where not exists (select 1 from forced where rel = 'media'::regclass);

create or replace function media_owner_deleted() returns trigger
    language plpgsql as $$
begin
    delete from media where model_type = tg_argv[0] and model_id = old.id;
    return old;
end $$;
do $$ declare tbl text; begin
    foreach tbl in array array['person_document', 'asset', 'expense', 'task', 'project', 'person', 'organization'] loop
        execute format('create or replace trigger media_owner_deleted after delete on %I for each row execute function media_owner_deleted(%L)', tbl, tbl);
    end loop;
end $$;

-- 4. Le righe delle quattro tabelle in `media`, controllate, poi via le tabelle.
do $$ begin
    if to_regclass('person_document_file') is not null then
        insert into media (tenant_id, id, model_type, model_id, collection, file_name, content_type,
                           size_bytes, sha256, encrypted, path, uploaded_by_account_id, created_at)
        select tenant_id, id, 'person_document', person_document_id, 'file', file_name, content_type,
               size_bytes, sha256, encrypted, path, uploaded_by_account_id, created_at
        from person_document_file;
    end if;
    if to_regclass('asset_file') is not null then
        insert into media (tenant_id, id, model_type, model_id, collection, file_name, content_type,
                           size_bytes, path, uploaded_by_account_id, created_at)
        select tenant_id, id, 'asset', asset_id, 'files', file_name, content_type,
               size_bytes, path, uploaded_by_account_id, created_at
        from asset_file;
    end if;
    if to_regclass('task_file') is not null then
        insert into media (tenant_id, id, model_type, model_id, collection, file_name, content_type,
                           size_bytes, path, uploaded_by_account_id, created_at)
        select tenant_id, id, 'task', task_id, 'files', file_name, content_type,
               size_bytes, path, uploaded_by_account_id, created_at
        from task_file;
    end if;
    if to_regclass('expense_attachment') is not null then
        insert into media (tenant_id, model_type, model_id, collection, file_name, content_type, path)
        -- il nome vecchio non aveva limiti, `media_file_name_check` vuole 1..200 caratteri
        select tenant_id, 'expense', expense_id, 'attachment',
               left(coalesce(nullif(btrim(file_name), ''), 'allegato'), 200), content_type, path
        from expense_attachment;
    end if;
end $$;

-- ogni riga vecchia ha la sua in `media` (stesso ente, proprietario e percorso; stesso `id` dove
-- c'era); le righe copiate per tabella si vedono come avvisi
set client_min_messages = notice;
do $$ declare r record; source bigint; copied bigint; begin
    for r in select * from (values
        ('person_document_file', 'person_document_id', 'person_document', 'file', true),
        ('asset_file', 'asset_id', 'asset', 'files', true),
        ('task_file', 'task_id', 'task', 'files', true),
        ('expense_attachment', 'expense_id', 'expense', 'attachment', false)) v(tbl, owner, model_type, collection, same_id)
    loop
        continue when to_regclass(r.tbl) is null;
        execute format('select count(*) from %I', r.tbl) into source;
        execute format('select count(*) from %I o join media m on m.tenant_id = o.tenant_id and m.model_type = %L
                        and m.collection = %L and m.model_id = o.%I and m.path = o.path %s',
                       r.tbl, r.model_type, r.collection, r.owner, case when r.same_id then 'and m.id = o.id' else '' end)
            into copied;
        if copied <> source then
            raise exception '%: % righe, % copiate in media', r.tbl, source, copied;
        end if;
        execute format('drop table %I', r.tbl);
        raise notice '%: % righe copiate in media', r.tbl, copied;
    end loop;
end $$;
set client_min_messages = warning;

-- 5. Colore e icona dei progetti (0008).
alter table project add column if not exists color text, add column if not exists icon text;
alter table project drop constraint if exists project_color_check;
alter table project add constraint project_color_check check (color ~ '^#[0-9a-f]{6}$');

-- 6. FORCE RLS e trigger `audit` di nuovo come prima (le tabelle tolte non ci sono più).
do $$ declare r record; begin
    for r in select f.rel from forced f join pg_class c on c.oid = f.rel loop
        execute format('alter table %s force row level security', r.rel);
    end loop;
    for r in select a.rel from audited a join pg_class c on c.oid = a.rel loop
        execute format('alter table %s enable trigger audit', r.rel);
    end loop;
end $$;

-- 7. Controlli finali: tabelle vecchie tolte, `media` con RLS forzata e senza audit, FORCE e audit rimessi.
do $$ begin
    if to_regclass('person_document_file') is not null or to_regclass('asset_file') is not null
       or to_regclass('task_file') is not null or to_regclass('expense_attachment') is not null then
        raise exception 'tabelle vecchie ancora presenti';
    end if;
    if not exists (select 1 from pg_class where oid = 'media'::regclass and relrowsecurity and relforcerowsecurity)
       or exists (select 1 from pg_trigger where tgrelid = 'media'::regclass and tgname = 'audit') then
        raise exception 'media senza RLS forzata o con il trigger audit';
    end if;
    if exists (select 1 from forced f join pg_class c on c.oid = f.rel where not c.relforcerowsecurity)
       or exists (select 1 from audited a join pg_trigger t on t.tgrelid = a.rel and t.tgname = 'audit' where t.tgenabled = 'D') then
        raise exception 'FORCE RLS o trigger audit non rimessi';
    end if;
end $$;

commit;
