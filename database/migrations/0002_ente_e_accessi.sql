-- 0002_ente_e_accessi.sql — Ente, sezioni, account e credenziali, ruoli e permessi, identità visiva, configurazione.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table legal_entity (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    name                    text not null,
    tax_code                text not null check (tax_code ~ '^[0-9]{11}$'),
    vat_number              text check (vat_number ~ '^[0-9]{11}$'),
    address                 text,
    fiscal_year_start_month smallint not null default 1 check ((fiscal_year_start_month >= 1) and (fiscal_year_start_month <= 12)),
    created_at              timestamp not null default (now() at time zone 'utc'),
    -- ── Entità giuridiche: codice stabile e forma dal catalogo ──
    code                    text not null constraint legal_entity_code_format check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    legal_form              text not null references platform.legal_form (code),
    ets_branch              boolean not null default false,  -- ramo ETS di un ente ecclesiastico
    dunning_policy          jsonb,
    stamp_duty              text not null default 'exempt' check (stamp_duty in ('exempt', 'virtual', 'physical')),
    stamp_duty_text         text,
    credit_validity_months  smallint check (credit_validity_months > 0),
    sepa_iban               text check (sepa_iban ~ '^[A-Z]{2}[0-9]{2}[A-Z0-9]{11,30}$'),
    -- come pagare (IBAN e causale, contanti in segreteria…), nel riepilogo che arriva all'iscrizione
    payment_instructions    text check (length(payment_instructions) <= 2000),
    primary key (tenant_id, id),
    unique (tenant_id, tax_code),
    constraint legal_entity_code unique (tenant_id, code),
    constraint legal_entity_stamp_duty_text check ((stamp_duty <> 'virtual') or (stamp_duty_text is not null))
);
alter table platform.stripe_account add constraint stripe_account_tenant_id_legal_entity_id_fkey foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id);

-- ── Iscrizioni a registri e riconoscimenti (prima numeri su legal_entity) ──
create table legal_entity_registration (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    registry        text not null check (registry ~ '^[a-z][a-z0-9_]*$'),
    number          text not null,
    since           date,
    until           date,
    check ((until is null) or (since is null) or (until >= since)),
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id) on delete cascade
);

-- ── Tipi di unità (sezione sportiva, scuola di musica, oratorio…) ──
create table unit_type (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    id        uuid not null default uuidv7(),
    code      text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n jsonb not null check (i18n_ok(name_i18n)),
    modules   jsonb not null default '[]'::jsonb check (jsonb_typeof(modules) = 'array'),
    defaults  jsonb not null default '{}'::jsonb,
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table section (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    code            text not null constraint section_code_format check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n       jsonb not null check (i18n_ok(name_i18n)),
    active          boolean not null default true,
    unit_type_id    uuid,
    primary key (tenant_id, id),
    unique (tenant_id, code),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, unit_type_id) references unit_type (tenant_id, id)
);

create table season (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    id        uuid not null default uuidv7(),
    code      text not null,  -- es. '2026/27'
    starts_on date not null,
    ends_on   date not null,
    status    text not null default 'draft' check (status in ('draft', 'open', 'closed')),
    check (ends_on > starts_on),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

-- Account sempre per ente (docs/analisi-funzionale.md §13.3): la stessa email in due enti
-- sono due account. Ogni account è una persona dell'ente.
create table account (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    person_id             uuid not null,
    email                 text not null,
    password_hash         text,  -- null finché l'invito non è accettato o con solo magic link
    totp_secret_enc       bytea,
    locale                text,
    status                text not null default 'invited' check (status in ('invited', 'active', 'disabled')),
    email_verified_at     timestamp,
    created_at            timestamp not null default (now() at time zone 'utc'),
    last_login_at         timestamp,
    totp_enabled_at       timestamp,
    totp_last_step        bigint,  -- ultimo intervallo di 30 secondi usato: lo stesso codice non vale due volte
    -- predefinito per il suo ruolo (lezioni per chi insegna, da fare per la segreteria).
    home_widgets          jsonb check (jsonb_typeof(home_widgets) = 'array'),
    -- Centro notifiche: le comunicazioni ricevute si rileggono nell'app; il segno dice fin dove le
    -- ha già viste chi accede.
    notifications_seen_at timestamp,
    -- "ricordami" della guardia di sessione di Laravel (non usato: le sessioni durano già 30 giorni)
    remember_token        text,
    primary key (tenant_id, id),
    unique (tenant_id, person_id)
);
create unique index account_email on account (tenant_id, lower(email));


-- Token monouso legato a un account: nel database solo l'hash, come per le sessioni.
create table auth_token (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    account_id uuid not null,
    purpose    text not null check (purpose in ('password_reset', 'magic_link', 'invite', 'login_2fa', 'handoff')),
    token_hash bytea not null unique,
    created_at timestamp not null default (now() at time zone 'utc'),
    expires_at timestamp not null,
    used_at    timestamp,
    primary key (tenant_id, id),
    foreign key (tenant_id, account_id) references account (tenant_id, id) on delete cascade
);
create index auth_token_account on auth_token (tenant_id, account_id, purpose) where (used_at is null);

-- Tentativi di accesso falliti, per email: oltre una soglia l'accesso si sospende per qualche minuto.
create table login_attempt (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    email     text not null,  -- minuscolo
    at        timestamp not null default (now() at time zone 'utc'),
    ip        text default app_ip()
);
create index login_attempt_email on login_attempt (tenant_id, email, at);

create table recovery_code (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    account_id uuid not null,
    code_hash  bytea not null,
    used_at    timestamp,
    primary key (tenant_id, id),
    foreign key (tenant_id, account_id) references account (tenant_id, id) on delete cascade
);
create index recovery_code_account on recovery_code (tenant_id, account_id) where (used_at is null);

-- La credenziale serializzata da webauthn-rs (identificativo, chiave pubblica, contatore): nessun
-- segreto, solo la parte pubblica.
create table account_passkey (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    account_id    uuid not null,
    credential_id bytea not null,
    credential    jsonb not null,
    name          text not null check ((length(name) >= 1) and (length(name) <= 60)),
    created_at    timestamp not null default (now() at time zone 'utc'),
    last_used_at  timestamp,
    primary key (tenant_id, id),
    unique (tenant_id, credential_id),
    foreign key (tenant_id, account_id) references account (tenant_id, id) on delete cascade
);
create index account_passkey_account on account_passkey (tenant_id, account_id);

-- Stato di una cerimonia WebAuthn in corso (registrazione o accesso), valido 5 minuti: la sfida
-- resta sul server e vale una volta sola.
create table webauthn_challenge (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    account_id uuid,
    purpose    text not null check (purpose in ('register', 'login')),
    state      jsonb not null,
    expires_at timestamp not null default ((now() at time zone 'utc') + '00:05:00'::interval),
    primary key (tenant_id, id),
    foreign key (tenant_id, account_id) references account (tenant_id, id) on delete cascade
);

-- Identità esterne collegate a un account: un'identità vale solo nell'ente in cui è collegata.
create table account_identity (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    account_id uuid not null,
    provider   text not null check (provider in ('google', 'microsoft', 'dev')),
    subject    text not null,
    email      text,
    linked_at  timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, provider, subject),
    foreign key (tenant_id, account_id) references account (tenant_id, id) on delete cascade
);

create table role (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    id        uuid not null default uuidv7(),
    key       text not null,
    name_i18n jsonb not null check (i18n_ok(name_i18n)),
    is_system boolean not null default false,
    reach     text not null default 'all' check (reach in ('all', 'section', 'group', 'own')),
    primary key (tenant_id, id),
    unique (tenant_id, key)
);

-- i permessi sono definiti nel codice (es. 'enrollment.write')
create table role_permission (
    -- i permessi sono definiti nel codice (es. 'enrollment.write')
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    role_id    uuid not null,
    permission text not null check (permission ~ '^[a-z_]+\.[a-z_]+$'),
    primary key (tenant_id, role_id, permission),
    foreign key (tenant_id, role_id) references role (tenant_id, id) on delete cascade
);

-- Ambito: tutte le colonne di ambito null = intero ente; altrimenti una sola valorizzata.
create table role_assignment (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    account_id        uuid not null,
    role_id           uuid not null,
    legal_entity_id   uuid,
    section_id        uuid,
    offer_id          uuid,
    valid_from        date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to          date,
    note              text,  -- Perché c'è l'assegnazione, per esempio "sostituisce il tesoriere durante le ferie".
    office_id         uuid,
    standing_group_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, account_id) references account (tenant_id, id) on delete cascade,
    foreign key (tenant_id, role_id) references role (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, section_id) references section (tenant_id, id),
    constraint role_assignment_dates check ((valid_to is null) or (valid_to >= valid_from)),
    check (num_nonnulls(legal_entity_id, section_id, offer_id, standing_group_id) <= 1)
);
create index role_assignment_account on role_assignment (tenant_id, account_id);
create index role_assignment_tenant_id_office_id_idx on role_assignment (tenant_id, office_id) where (office_id is not null);

create table api_key (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    name                  text not null check (length(trim(both from name)) > 0),
    prefix                text not null,
    token_hash            bytea not null unique,
    scopes                jsonb not null check ((jsonb_typeof(scopes) = 'array') and (scopes <> '[]'::jsonb) and (scopes <@ '["enrollments.read", "offers.read"]'::jsonb)),
    created_by_account_id uuid,
    created_at            timestamp not null default (now() at time zone 'utc'),
    last_used_at          timestamp,
    revoked_at            timestamp,
    -- F14): una finestra di un minuto per chiave, contata nello stesso aggiornamento dell'ultimo uso.
    window_started_at     timestamp,
    window_count          integer not null default 0,
    primary key (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

-- Server MCP con OAuth 2.1 (backend/src/oauth.rs, mcp.rs): i client si registrano da soli
-- (RFC 7591), l'account li autorizza con uno scope e riceve token legati all'autorizzazione.
-- Dei token si tiene solo l'hash.
create table oauth_client (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    client_id     text not null unique,
    client_name   text not null check (length(trim(both from client_name)) > 0),
    redirect_uris jsonb not null check (case when jsonb_typeof(redirect_uris) = 'array' then jsonb_array_length(redirect_uris) between 1 and 10 else false end),
    created_at    timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id)
);

create table oauth_grant (
    tenant_id    uuid not null default app_tenant() references platform.tenant (id),
    id           uuid not null default uuidv7(),
    client_id    uuid not null,
    account_id   uuid not null,
    scope        text not null check (scope in ('read', 'write')),
    created_at   timestamp not null default (now() at time zone 'utc'),
    last_used_at timestamp,
    revoked_at   timestamp,
    primary key (tenant_id, id),
    foreign key (tenant_id, client_id) references oauth_client (tenant_id, id) on delete cascade,
    foreign key (tenant_id, account_id) references account (tenant_id, id) on delete cascade
);

-- Codici di autorizzazione, token di accesso e di aggiornamento.
create table oauth_token (
    tenant_id      uuid not null default app_tenant() references platform.tenant (id),
    token_hash     bytea not null unique,
    grant_id       uuid not null,
    kind           text not null check (kind in ('code', 'access', 'refresh')),
    code_challenge text,
    redirect_uri   text,
    expires_at     timestamp not null,
    used_at        timestamp,
    check ((kind = 'code') = ((code_challenge is not null) and (redirect_uri is not null))),
    primary key (tenant_id, token_hash),
    foreign key (tenant_id, grant_id) references oauth_grant (tenant_id, id) on delete cascade
);
create index oauth_token_grant on oauth_token (tenant_id, grant_id);

create table branding (
    tenant_id                  uuid not null default app_tenant() references platform.tenant (id),
    id                         uuid not null default uuidv7() unique,
    legal_entity_id            uuid not null,
    logo_sha256                text,
    primary_color              text not null default '#1f1d1a' check (primary_color ~ '^#[0-9a-f]{6}$'),
    secondary_color            text not null default '#6b655c' check (secondary_color ~ '^#[0-9a-f]{6}$'),
    updated_at                 timestamp not null default (now() at time zone 'utc'),
    president_signature_sha256 text,
    secretary_signature_sha256 text,
    primary key (tenant_id, legal_entity_id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id) on delete cascade
);

-- Immagini per impronta SHA-256: non cambiano mai, così un documento emesso che nomina un logo
-- lo ritrova identico anche dopo un cambio di logo, senza ricopiarlo nei suoi dati.
-- shortcut: i byte stanno nel database finché non c'è l'archivio dei file (`attachment`)
create table brand_asset (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    sha256        text not null check (sha256 ~ '^[0-9a-f]{64}$'),
    content_type  text not null check (content_type in ('image/png', 'image/jpeg', 'image/svg+xml', 'image/webp')),
    path          text not null,  -- file cifrato sul disco di Laravel (files.rs), al massimo 512 KB
    created_at    timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, sha256)
);
alter table branding add constraint branding_tenant_id_logo_sha256_fkey foreign key (tenant_id, logo_sha256) references brand_asset (tenant_id, sha256);
alter table branding add constraint branding_tenant_id_president_signature_sha256_fkey foreign key (tenant_id, president_signature_sha256) references brand_asset (tenant_id, sha256);
alter table branding add constraint branding_tenant_id_secretary_signature_sha256_fkey foreign key (tenant_id, secretary_signature_sha256) references brand_asset (tenant_id, sha256);

create table tenant_profile (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    profile_code    text not null,
    profile_version integer not null,
    applied_at      timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, profile_code)
);

create table term_label (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    section_id uuid,  -- null = tutto l'ente; un'unità sostituisce l'ente per le sue pagine
    term       text not null check (term in ('section', 'offer', 'participant', 'staff', 'occurrence', 'event', 'space')),
    -- per lingua: [singolare, plurale], es. {"it": ["allievo", "allievi"]}
    labels     jsonb not null check (jsonb_typeof(labels) = 'object'),
    primary key (tenant_id, id),
    unique nulls not distinct (tenant_id, section_id, term),
    foreign key (tenant_id, section_id) references section (tenant_id, id) on delete cascade
);

create table config_snapshot (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    direction       text not null check (direction in ('export', 'import')),
    format_version  text not null,
    sections        jsonb not null check (jsonb_typeof(sections) = 'array'),
    sha256          text not null,
    mode            text check (mode in ('dry_run', 'apply')),  -- per l'import: `dry_run` o `apply`
    status          text not null check (status in ('valid', 'invalid', 'applied', 'failed')),
    diff            jsonb,
    profile_code    text,  -- profilo da cui viene (applicazione di un profilo)
    profile_version integer,
    operation_id    uuid,
    account_id      uuid default app_setting_uuid('app.account_id'),
    created_at      timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id)
);

-- Festività e chiusure dell'ente (5/11/2026): le lezioni che cadono in quei giorni diventano
-- «Festività» da sole, ma restano modificabili; togliendo la festività tornano da registrare se
-- nessuno le ha cambiate (`occurrence.holiday_id` dice quali ha segnato lei).
create table holiday (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    starts_on  date not null,
    ends_on    date not null,
    name       text not null check ((length(trim(both from name)) >= 1) and (length(trim(both from name)) <= 120)),
    created_at timestamp not null default (now() at time zone 'utc'),
    check (ends_on >= starts_on),
    primary key (tenant_id, id)
);
create index holiday_tenant_id_starts_on_idx on holiday (tenant_id, starts_on);

-- Widget configurabili (5/11/2026), come in pretix: ogni widget ha un codice, mostra gli eventi,
-- le attività o la prenotazione degli spazi (tutti, o uno solo per codice) e ha il suo stile
-- (colori, angoli, carattere). La pagina /widget/w/<codice> lo mostra nei siti autorizzati.
create table widget (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    code       text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name       text not null check (length(trim(both from name)) > 0),
    kind       text not null check (kind in ('activities', 'spaces')),
    target     text,  -- il codice dell'evento o dello spazio da mostrare da solo; null = tutti
    style      jsonb not null default '{}'::jsonb check (jsonb_typeof(style) = 'object'),
    created_at timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

-- /widget/… si incorniciano solo da queste origini (Content-Security-Policy frame-ancestors).
create table widget_origin (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    origin    text not null check (origin ~ '^https?://[a-z0-9.-]+(:[0-9]{1,5})?$'),
    primary key (tenant_id, origin)
);

-- solo inserimenti
create table audit_log (
    tenant_id    uuid not null default app_tenant() references platform.tenant (id),  -- solo inserimenti
    id           bigint generated always as identity not null,
    at           timestamp not null default (now() at time zone 'utc'),
    account_id   uuid,
    operator_id  uuid,  -- operatore di piattaforma in impersonazione
    action       text not null check (action in ('create', 'update', 'delete', 'read', 'login', 'export', 'impersonate', 'restore', 'purge', 'merge', 'undo', 'mcp')),
    entity       text not null,
    entity_id    uuid,
    before       jsonb,
    after        jsonb,
    ip           text,
    -- Raggruppa le scritture di un'operazione (fusione, decesso, import, eliminazione) per poterla annullare.
    operation_id uuid,
    primary key (tenant_id, id)
);
create index audit_log_entity on audit_log (tenant_id, entity, entity_id);
create index audit_log_operation on audit_log (tenant_id, operation_id) where (operation_id is not null);

-- "Succede qualcosa" (iscrizione creata, pagamento registrato): scritto dall'API nella stessa
-- transazione della modifica; lo leggono webhook, automazioni e notifiche (analisi §19).
create table domain_event (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    type          text not null check (type ~ '^[a-z_]+(\.[a-z_]+)+$'),
    subject_table text not null,
    subject_id    uuid,
    occurred_at   timestamp not null default (now() at time zone 'utc'),
    account_id    uuid default app_setting_uuid('app.account_id'),
    operation_id  uuid default app_setting_uuid('app.operation_id'),
    payload       jsonb not null default '{}'::jsonb,
    primary key (tenant_id, id)
);
create index domain_event_subject on domain_event (tenant_id, subject_table, subject_id);
create index domain_event_type on domain_event (tenant_id, type, occurred_at);

create trigger login_failure_copy
    after insert
    on login_attempt
    for each row
    execute function login_failure_copy();
