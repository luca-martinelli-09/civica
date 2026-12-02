-- 0001_piattaforma.sql — Piattaforma: estensioni, funzioni di base, tabelle comuni a tutti gli enti (fuori dalla RLS) e loro dati.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.
--
-- Requisiti: PostgreSQL 18 (uuidv7) e due ruoli già creati (db/init/00-ruoli.sql):
--   app_owner  proprietario degli oggetti, esegue le migrazioni
--   app_user   usato dall'API e dal worker; LOGIN, senza BYPASSRLS
--
-- Convenzioni (docs/schema-dati.md):
--   - ogni tabella di un ente ha tenant_id, PK (tenant_id, id) e FK composite: un riferimento
--     non può puntare a una riga di un altro ente nemmeno per errore;
--   - RLS su tenant_id = app_tenant() (0011): senza app.tenant_id impostato non si vede nulla;
--   - importi in centesimi (bigint), testi traducibili in jsonb {"it": "...", "en": "..."};
--   - testi che finiscono su documenti fiscali restano in italiano e non sono traducibili.

create extension if not exists btree_gist;
create extension if not exists pg_trgm;

create schema platform;

create function app_tenant() returns uuid
    language sql stable
    as $$ select nullif(current_setting('app.tenant_id', true), '')::uuid $$;

create function i18n_ok(j jsonb) returns boolean
    language sql immutable
    as $$ select jsonb_typeof(j) = 'object' and j <> '{}'::jsonb $$;

create table platform.tenant (
    id                uuid primary key default uuidv7(),
    slug              text not null unique check (slug ~ '^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$'),
    name              text not null,
    status            text not null default 'active' check (status in ('active', 'inactive')),
    default_locale    text not null default 'it',
    locales           text[] not null default '{it}'::text[],
    created_at        timestamptz not null default now(),
    require_staff_2fa boolean not null default true,
    dpa_accepted_at   timestamptz,
    dpa_version       text,
    family_signup     boolean not null default false,
    hidden_modules    text[] not null default '{}'::text[],
    check (default_locale = any (locales))
);

-- I webhook di Stripe Connect arrivano prima di sapere l'ente: si risale da qui.
create table platform.stripe_account (
    account_id      text primary key,
    tenant_id       uuid not null,
    legal_entity_id uuid not null,
    charges_enabled boolean not null default false,
    updated_at      timestamptz not null default now(),
    unique (tenant_id, legal_entity_id)
);

create table platform.webhook_event (
    provider     text not null,
    event_id     text not null,
    received_at  timestamptz not null default now(),
    processed_at timestamptz,
    primary key (provider, event_id)
);

-- Coda dei job (SELECT … FOR UPDATE SKIP LOCKED). Il worker imposta app.tenant_id del job prima di eseguirlo.
create table platform.job (
    id           bigint generated always as identity primary key,
    tenant_id    uuid references platform.tenant (id),
    kind         text not null,
    payload      jsonb not null default '{}'::jsonb,
    run_at       timestamptz not null default now(),
    attempts     integer not null default 0,
    max_attempts integer not null default 5,
    locked_until timestamptz,
    last_error   text,
    done_at      timestamptz,
    created_at   timestamptz not null default now()
);
create index job_ready on platform.job (run_at) where (done_at is null);

-- Chiave dati dell'ente, cifrata con la chiave della piattaforma (MASTER_KEY, solo nell'ambiente
-- dell'applicazione): una copia del database da sola non basta a leggere i segreti degli enti.
create table platform.tenant_key (
    tenant_id   uuid not null references platform.tenant (id),
    version     integer not null,
    wrapped_key bytea not null,
    active      boolean not null default true,
    created_at  timestamptz not null default now(),
    primary key (tenant_id, version)
);
create unique index tenant_key_active on platform.tenant_key (tenant_id) where active;

-- Fuori dalla RLS come platform.tenant: serve a risolvere l'ente prima di conoscerlo. L'API
-- filtra sempre per tenant_id. I sottodomini della piattaforma non stanno qui: vengono dallo slug.
create table platform.tenant_domain (
    host               text primary key check ((host = lower(host)) and (host ~ '^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z0-9-]{2,63}$')),
    tenant_id          uuid not null references platform.tenant (id),
    kind               text not null default 'custom' check (kind in ('platform', 'custom')),
    status             text not null default 'pending' check (status in ('pending', 'active', 'failed', 'disabled')),
    verification_token text not null,
    verified_at        timestamptz,
    last_checked_at    timestamptz,
    is_primary         boolean not null default false,
    landing            jsonb,
    allow_backoffice   boolean not null default false,
    default_locale     text,
    created_at         timestamptz not null default now()
);
create index tenant_domain_tenant on platform.tenant_domain (tenant_id);
create unique index tenant_domain_primary on platform.tenant_domain (tenant_id) where is_primary;

-- ── Catalogo delle forme giuridiche, uguale per tutti gli enti ──
create table platform.legal_form (
    code           text primary key,
    name_i18n      jsonb not null check (i18n_ok(name_i18n)),
    has_members    boolean not null,
    has_governance boolean not null,
    can_be_ets     boolean not null,
    defaults       jsonb not null default '{}'::jsonb
);

-- Accesso in corso (10 minuti, una volta sola): fuori dalla RLS perché il ritorno dal fornitore
-- arriva sull'indirizzo della piattaforma, prima di sapere quale ente.
create table platform.sso_state (
    state_hash    bytea primary key,
    tenant_id     uuid not null references platform.tenant (id) on delete cascade,
    provider      text not null,
    nonce         text not null,
    code_verifier text not null,
    return_origin text not null,
    next_path     text not null default '/',
    expires_at    timestamptz not null default (now() + '00:10:00'::interval)
);

create table platform.revenue_nature (
    code            text primary key,
    name_i18n       jsonb not null check (i18n_ok(name_i18n)),
    treatment       text not null check (treatment in ('institutional', 'commercial', 'exempt', 'excluded')),
    receipt_wording text,
    sort            smallint not null default 0
);

create table platform.tax_rule (
    code                  text primary key,
    name_i18n             jsonb not null check (i18n_ok(name_i18n)),
    legal_ref             text not null,
    percent               numeric(5,2) not null,
    cap_cents             bigint,
    min_age               smallint,
    max_age               smallint,
    requires_registration text[] not null default '{}'::text[],
    wording               text not null,
    valid_from            date not null,
    valid_to              date
);

create table platform.email_suppression (
    email      text primary key check (email = lower(email)),
    kind       text not null check (kind in ('permanent', 'temporary', 'complaint')),
    reason     text,
    soft_count integer not null default 0,
    suppressed boolean not null default false,
    updated_at timestamptz not null default now()
);

create table platform.operator (
    id            uuid primary key default uuidv7(),
    email         text not null unique check (email = lower(email)),
    name          text not null,
    password_hash text not null,
    active        boolean not null default true,
    created_at    timestamptz not null default now()
);

create table platform.operator_session (
    id          uuid primary key default uuidv7(),
    operator_id uuid not null references platform.operator (id),
    token_hash  bytea not null unique,
    expires_at  timestamptz not null,
    created_at  timestamptz not null default now()
);

create table platform.support_access (
    id           uuid primary key default uuidv7(),
    tenant_id    uuid not null references platform.tenant (id),
    operator_id  uuid not null references platform.operator (id),
    account_id   uuid not null,
    reason       text not null check (length(trim(both from reason)) >= 10),
    handoff_hash bytea unique,
    started_at   timestamptz not null default now(),
    ends_at      timestamptz not null,
    claimed_at   timestamptz
);
create index support_access_tenant on platform.support_access (tenant_id, started_at desc);

create table platform.access_recovery (
    id                       uuid primary key default uuidv7(),
    tenant_id                uuid not null references platform.tenant (id),
    operator_id              uuid not null references platform.operator (id),
    representative_name      text not null,
    representative_tax_code  text not null,
    document_checked         boolean not null check (document_checked),
    minutes                  text not null check (length(trim(both from minutes)) >= 20),
    new_admin_first_name     text not null,
    new_admin_last_name      text not null,
    new_admin_email          text not null check (new_admin_email = lower(new_admin_email)),
    opened_at                timestamptz not null default now(),
    wait_until               timestamptz not null,
    notified                 integer not null default 0,
    objection_hash           bytea not null unique,
    objected_at              timestamptz,
    completed_at             timestamptz,
    completed_by_operator_id uuid references platform.operator (id)
);
create index access_recovery_tenant on platform.access_recovery (tenant_id, opened_at desc);

create table platform.network (
    id              uuid primary key default uuidv7(),
    owner_tenant_id uuid not null unique references platform.tenant (id),
    name            text not null check (length(trim(both from name)) > 0),
    created_at      timestamptz not null default now()
);

create table platform.network_member (
    network_id uuid not null references platform.network (id) on delete cascade,
    tenant_id  uuid not null references platform.tenant (id),
    status     text not null default 'invited' check (status in ('invited', 'active', 'left')),
    shares     text[] not null default '{}'::text[] check (shares <@ array['members', 'enrollments', 'revenue']),
    invited_at timestamptz not null default now(),
    joined_at  timestamptz,
    changed_at timestamptz not null default now(),
    primary key (network_id, tenant_id)
);

-- prenotazioni, recupero della password, link di accesso): un contatore per finestra, condiviso
-- fra le istanze dell'API. Il worker toglie i contatori vecchi.
create table platform.rate_limit (
    key               text primary key,
    window_started_at timestamptz not null,
    hits              integer not null
);

-- tentativo fallito (password o codice della verifica in due passaggi) lascia una riga anche nella
-- piattaforma, senza l'email (solo un'impronta per contare gli account diversi) e senza RLS, così
-- la console vede gli attacchi che attraversano gli enti. I tentativi dell'ente si cancellano dopo
-- un accesso riuscito; queste righe restano 30 giorni (le toglie il worker).
create table platform.login_failure (
    at         timestamptz not null default now(),
    tenant_id  uuid not null references platform.tenant (id),
    email_hash text not null,
    ip         inet
);
create index login_failure_at on platform.login_failure (at);

create function app_setting_uuid(name text) returns uuid
    language sql stable
    as $$ select nullif(current_setting(name, true), '')::uuid $$;

create function app_ip() returns inet
    language sql stable
    as $$ select nullif(current_setting('app.ip', true), '')::inet $$;

create function login_failure_copy() returns trigger
    language plpgsql
    as $$
begin
    insert into platform.login_failure (at, tenant_id, email_hash, ip)
    values (new.at, new.tenant_id, left(encode(sha256(convert_to(new.email, 'UTF8')), 'hex'), 16), new.ip);
    return new;
end $$;

insert into platform.legal_form (code, name_i18n, has_members, has_governance, can_be_ets, defaults) values
    ('aps', '{"en": "Social promotion association", "it": "Associazione di promozione sociale"}', true, true, true, '{}'),
    ('asd', '{"en": "Amateur sports association", "it": "Associazione sportiva dilettantistica"}', true, true, true, '{}'),
    ('ecclesiastical', '{"en": "Church body", "it": "Ente ecclesiastico"}', false, false, true, '{}'),
    ('ets', '{"en": "Other third-sector body", "it": "Altro ente del Terzo settore"}', true, true, true, '{}'),
    ('odv', '{"en": "Voluntary organisation", "it": "Organizzazione di volontariato"}', true, true, true, '{}'),
    ('other', '{"en": "Other", "it": "Altra forma"}', true, true, false, '{}'),
    ('ssd', '{"en": "Amateur sports company", "it": "Società sportiva dilettantistica"}', true, true, false, '{}');

insert into platform.revenue_nature (code, name_i18n, treatment, receipt_wording, sort) values
    ('donation', '{"en": "Donation", "it": "Erogazione liberale"}', 'excluded', null, 3),
    ('five_per_thousand', '{"en": "5 per thousand", "it": "5 per mille"}', 'excluded', null, 5),
    ('fundraising', '{"en": "Fundraising", "it": "Raccolta fondi"}', 'excluded', null, 6),
    ('membership_fee', '{"en": "Membership fee", "it": "Quota associativa"}', 'institutional', null, 1),
    ('other_activities', '{"en": "Other activities", "it": "Attività diverse"}', 'commercial', null, 7),
    ('public_contribution', '{"en": "Public contribution", "it": "Contributo pubblico"}', 'excluded', null, 4),
    ('reimbursement', '{"en": "Expense reimbursement", "it": "Rimborso spese"}', 'excluded', null, 8),
    ('security_deposit', '{"en": "Security deposit", "it": "Deposito cauzionale"}', 'excluded', null, 9),
    ('specific_consideration', '{"en": "Specific consideration", "it": "Corrispettivo specifico"}', 'institutional', null, 2);

insert into platform.tax_rule (code, name_i18n, legal_ref, percent, cap_cents, min_age, max_age, requires_registration, wording, valid_from, valid_to) values
    ('donation_asd', '{"en": "Donation to an amateur sports club", "it": "Erogazione liberale a un''ASD"}', 'art. 15, comma 1, lettera i-ter, TUIR', 19.00, 150000, null, null, '{sport_registry}', 'Erogazione liberale in denaro di {beneficiary}, versata con mezzo tracciabile a un''associazione sportiva dilettantistica: detraibile ai sensi dell''art. 15, comma 1, lettera i-ter, del TUIR.', '2003-01-01', null),
    ('donation_ets', '{"en": "Donation to a third-sector body", "it": "Erogazione liberale a un ETS"}', 'art. 83, D.Lgs. 117/2017', 30.00, 3000000, null, null, '{runts}', 'Erogazione liberale in denaro di {beneficiary}, versata con mezzo tracciabile a un ente del Terzo settore iscritto al RUNTS: detraibile ai sensi dell''art. 83, comma 1, del D.Lgs. 117/2017 o, in alternativa, deducibile nei limiti del comma 2.', '2018-01-01', null),
    ('music_e_quater', '{"en": "Children''s music lessons", "it": "Studio della musica dei ragazzi"}', 'art. 15, comma 1, lettera e-quater, TUIR', 19.00, 100000, 5, 18, '{regional_music_schools,pa_recognition}', 'Spesa sostenuta per l''iscrizione e l''abbonamento di {beneficiary}, nato/a il {birth_date}, a scuola di musica iscritta nei registri regionali o riconosciuta da una pubblica amministrazione, detraibile ai sensi dell''art. 15, comma 1, lettera e-quater, del TUIR.', '2021-01-01', null),
    ('sport_i_quinquies', '{"en": "Children''s sport", "it": "Attività sportiva dei ragazzi"}', 'art. 15, comma 1, lettera i-quinquies, TUIR', 19.00, 21000, 5, 18, '{sport_registry}', 'Spesa sostenuta per la pratica sportiva dilettantistica di {beneficiary}, nato/a il {birth_date}, detraibile ai sensi dell''art. 15, comma 1, lettera i-quinquies, del TUIR.', '2007-01-01', null);
