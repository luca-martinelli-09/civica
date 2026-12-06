-- 0008_organi_e_staff.sql — Organi, cariche, compiti; staff, compensi, rimborsi spese, tutela dei minori, pratiche.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table body_type (
    tenant_id          uuid not null default app_tenant() references platform.tenant (id),
    id                 uuid not null default uuidv7(),
    code               text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n          jsonb not null check (i18n_ok(name_i18n)),
    -- `members` (soci con diritto di voto) o `offices` (titolari delle cariche)
    members_from       text not null default 'offices' check (members_from in ('members', 'offices')),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table body (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    code                    text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    legal_entity_id         uuid not null,
    body_type_id            uuid not null,
    name_i18n               jsonb not null check (i18n_ok(name_i18n)),
    -- Organi nella pagina trasparenza: l'ente sceglie quali pubblicare; per ognuno le cariche
    -- dell'anno con il compenso annuo (0 = a titolo gratuito).
    published               boolean not null default false,
    primary key (tenant_id, id),
    unique (tenant_id, code),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, body_type_id) references body_type (tenant_id, id)
);

create table office (
    tenant_id                  uuid not null default app_tenant() references platform.tenant (id),
    id                         uuid not null default uuidv7(),
    body_id                    uuid not null,
    person_id                  uuid not null,
    -- codice dell'elenco `office_roles` (presidente, vicepresidente, tesoriere, consigliere…)
    role                       text not null,
    -- chi l'ha eletto o nominato, come si scrive nel libro delle adunanze (es. «Assemblea dei soci del
    -- 12/04/2025»): le adunanze stanno su un libro a parte
    appointed_by               text,
    starts_on                  date not null default ((now() at time zone 'Europe/Rome')::date),
    term_ends_on               date,
    runts_notified_on          date,
    ended_on                   date,
    end_reason                 text,
    compensation_cents         bigint check (compensation_cents >= 0),
    check ((ended_on is null) or (ended_on >= starts_on)),
    primary key (tenant_id, id),
    foreign key (tenant_id, body_id) references body (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);
create index office_tenant_id_body_id_idx on office (tenant_id, body_id) where (ended_on is null);
alter table role_assignment add constraint role_assignment_tenant_id_office_id_fkey foreign key (tenant_id, office_id) references office (tenant_id, id);

-- Progetti e cose da fare: un progetto raggruppa le cose da fare e ha i suoi stati; le cose da fare
-- senza progetto stanno nella lista personale dell'ente, con gli stati dell'ente (project_id nullo).
create table project (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    name                  text not null check (length(trim(both from name)) > 0),
    description           text,
    archived_at           timestamp,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table task_status (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    project_id uuid,
    name       text not null,
    -- aperto, in attesa o chiuso: la chiusura mette `closed_at` alla cosa da fare
    category   text not null check (category in ('open', 'waiting', 'closed')),
    position   integer not null,
    primary key (tenant_id, id),
    foreign key (tenant_id, project_id) references project (tenant_id, id) on delete cascade
);
create unique index task_status_name on task_status (tenant_id, coalesce(project_id, '00000000-0000-0000-0000-000000000000'), lower(name));

create table task (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    project_id            uuid,
    title                 text not null check (length(trim(both from title)) > 0),
    description           text,
    status_id             uuid not null,
    due_on                date,
    position              integer not null default 0,
    closed_at             timestamp,
    closed_by_person_id   uuid,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, project_id) references project (tenant_id, id) on delete cascade,
    foreign key (tenant_id, status_id) references task_status (tenant_id, id),
    foreign key (tenant_id, closed_by_person_id) references person (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);
create index task_tenant_id_project_id_idx on task (tenant_id, project_id);

create table task_assignee (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    -- l'audit e `undo_operation` (annullare una fusione) ritrovano la riga per `id`
    id        uuid not null default uuidv7(),
    task_id   uuid not null,
    person_id uuid not null,
    primary key (tenant_id, id),
    unique (tenant_id, task_id, person_id),
    foreign key (tenant_id, task_id) references task (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);

create table task_contact (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    task_id         uuid not null,
    person_id       uuid,
    organization_id uuid,
    check (num_nonnulls(person_id, organization_id) = 1),
    primary key (tenant_id, id),
    foreign key (tenant_id, task_id) references task (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, organization_id) references organization (tenant_id, id)
);
create unique index task_contact_person on task_contact (tenant_id, task_id, person_id) where person_id is not null;
create unique index task_contact_organization on task_contact (tenant_id, task_id, organization_id) where organization_id is not null;

-- Allegati di una cosa da fare: come quelli dei beni, niente trigger d'audit (i byte non vanno nel registro).
create table task_file (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    task_id                uuid not null,
    file_name              text not null check ((length(file_name) >= 1) and (length(file_name) <= 200)),
    content_type           text not null,
    size_bytes             integer not null check (size_bytes > 0),
    path                   text not null,  -- file cifrato sul disco di Laravel (files.rs)
    uploaded_by_account_id uuid,
    created_at             timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    foreign key (tenant_id, task_id) references task (tenant_id, id) on delete cascade,
    foreign key (tenant_id, uploaded_by_account_id) references account (tenant_id, id)
);
create index task_file_tenant_id_task_id_idx on task_file (tenant_id, task_id);

-- lo storico dei contatti (0003) può nascere da una cosa da fare
alter table contact_log add foreign key (tenant_id, task_id) references task (tenant_id, id) on delete set null (task_id);

create table engagement (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    person_id              uuid not null,
    section_id             uuid not null,
    -- volontario, lavoro sportivo, occasionale, dipendente, partita IVA: le soglie sono promemoria
    classification         text not null check (classification in ('volunteer', 'sport_work', 'occasional', 'employee', 'vat')),
    role                   text not null,
    valid_from             date not null,
    valid_to               date,
    rate                   jsonb,  -- `{"kind": "hourly|per_lesson|flat", "amount_cents": 2500}`
    letter_document_id     uuid,
    letter_acknowledged_at timestamp,
    rasd_notified_on       date,
    note                   text,
    created_at             timestamp not null default (now() at time zone 'utc'),
    check ((valid_to is null) or (valid_to >= valid_from)),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, section_id) references section (tenant_id, id),
    foreign key (tenant_id, letter_document_id) references issued_document (tenant_id, id)
);
create index engagement_tenant_id_person_id_idx on engagement (tenant_id, person_id);

create table payee_bank_account (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    person_id              uuid not null,
    iban_enc               bytea not null,
    iban_last4             text not null,
    holder_name            text not null check (length(trim(both from holder_name)) > 0),
    valid_from             date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to               date,
    entered_by_account_id  uuid,
    verified_by_account_id uuid,
    verified_at            timestamp,
    check ((verified_by_account_id is null) or (verified_by_account_id is distinct from entered_by_account_id)),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, entered_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, verified_by_account_id) references account (tenant_id, id)
);
create unique index payee_bank_account_current on payee_bank_account (tenant_id, person_id) where (valid_to is null);

create table payout_batch (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    legal_entity_id       uuid not null,
    execution_date        date not null,
    status                text not null default 'draft' check (status in ('draft', 'exported', 'paid')),
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table compensation (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    engagement_id         uuid not null,
    period_start          date not null,
    period_end            date not null,
    units                 numeric(10,2),  -- ore o lezioni dal registro
    amount_cents          bigint not null check (amount_cents >= 0),
    payout_batch_id       uuid,
    paid_to_account_id    uuid,  -- l'IBAN usato nella distinta (cifrato, com'era quel giorno)
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    check (period_end >= period_start),
    primary key (tenant_id, id),
    constraint compensation_tenant_id_engagement_id_period_start_period_en_key unique (tenant_id, engagement_id, period_start, period_end),
    foreign key (tenant_id, engagement_id) references engagement (tenant_id, id),
    foreign key (tenant_id, payout_batch_id) references payout_batch (tenant_id, id),
    foreign key (tenant_id, paid_to_account_id) references payee_bank_account (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table compensation_declaration (
    tenant_id            uuid not null default app_tenant() references platform.tenant (id),
    id                   uuid not null default uuidv7(),
    person_id            uuid not null,
    year                 smallint not null,
    -- compensi per lavoro sportivo ricevuti da altri enti nell'anno, dichiarati dal collaboratore
    other_entities_cents bigint not null check (other_entities_cents >= 0),
    declared_on          date not null default ((now() at time zone 'Europe/Rome')::date),
    primary key (tenant_id, id),
    unique (tenant_id, person_id, year),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);

create table expense_claim (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    legal_entity_id       uuid not null,
    person_id             uuid not null,
    -- `documented` (con giustificativo) o `self_certified` (autocertificato, nei limiti di legge)
    kind                  text not null check (kind in ('documented', 'self_certified')),
    description           text not null check (length(trim(both from description)) > 0),
    amount_cents          bigint not null check (amount_cents > 0),
    incurred_on           date not null,
    status                text not null default 'submitted' check (status in ('submitted', 'approved', 'rejected')),
    decided_by_account_id uuid,
    decided_at            timestamp,
    rejection_reason      text,
    payout_batch_id       uuid,
    paid_to_account_id    uuid,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    check ((payout_batch_id is null) or (status = 'approved')),
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, decided_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, payout_batch_id) references payout_batch (tenant_id, id),
    foreign key (tenant_id, paid_to_account_id) references payee_bank_account (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table insurance_policy (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    insurer         text not null check (length(trim(both from insurer)) > 0),
    number          text not null check (length(trim(both from number)) > 0),
    -- `volunteers`, `members`, `activities`, `third_party`
    covers          jsonb not null default '[]'::jsonb check ((jsonb_typeof(covers) = 'array') and (covers <@ '["volunteers", "members", "activities", "third_party"]'::jsonb)),
    valid_from      date not null,
    valid_to        date not null,
    note            text,
    check (valid_to >= valid_from),
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);

create table safeguarding_officer (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    person_id       uuid not null,
    valid_from      date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to        date,
    contact_email   text,
    public          boolean not null default true,  -- nome e recapito sulla pagina pubblica dell'ente
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);
create unique index safeguarding_officer_current on safeguarding_officer (tenant_id, legal_entity_id) where (valid_to is null);

create table conduct_code (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    version         integer not null,
    title           text not null,
    body            text not null,
    published_on    date not null default ((now() at time zone 'Europe/Rome')::date),
    -- dopo quanti mesi l'accettazione va rinnovata; null = vale finché non esce una nuova versione
    renew_months    integer check (renew_months > 0),
    primary key (tenant_id, id),
    unique (tenant_id, legal_entity_id, version),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);

create table conduct_acceptance (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    conduct_code_id        uuid not null,
    person_id              uuid not null,
    accepted_at            timestamp not null default (now() at time zone 'utc'),
    -- `portal` (la persona o il tutore) o `paper` (registrata dalla segreteria)
    channel                text not null check (channel in ('portal', 'paper')),
    recorded_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, conduct_code_id) references conduct_code (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, recorded_by_account_id) references account (tenant_id, id)
);
create index conduct_acceptance_person on conduct_acceptance (tenant_id, person_id, conduct_code_id);

-- Senza trigger di audit: una segnalazione anonima non deve lasciare l'account di chi scrive.
-- Le letture del responsabile si registrano a mano.
create table safeguarding_report (
    tenant_id            uuid not null default app_tenant() references platform.tenant (id),
    id                   uuid not null default uuidv7(),
    legal_entity_id      uuid not null,
    submitted_at         timestamp not null default (now() at time zone 'utc'),
    reporter_person_id   uuid,
    body_enc             bytea not null,
    status               text not null default 'received' check (status in ('received', 'in_progress', 'closed')),
    handled_by_person_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, reporter_person_id) references person (tenant_id, id),
    foreign key (tenant_id, handled_by_person_id) references person (tenant_id, id)
);

create table practice_type (
    tenant_id    uuid not null default app_tenant() references platform.tenant (id),
    id           uuid not null default uuidv7(),
    code         text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n    jsonb not null check (i18n_ok(name_i18n)),
    states       jsonb not null check ((jsonb_typeof(states) = 'array') and (states <> '[]'::jsonb)),  -- stati in ordine, il primo è quello iniziale
    public_grant boolean not null default false,
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table practice (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    practice_type_id      uuid not null,
    legal_entity_id       uuid not null,
    organization_id       uuid,
    title                 text not null check (length(trim(both from title)) > 0),
    state                 text not null,
    amount_cents          bigint check (amount_cents >= 0),
    due_on                date,
    -- l'incasso: per i contributi pubblici è quello che va in trasparenza (criterio di cassa)
    received_on           date,
    received_cents        bigint check (received_cents >= 0),
    published             boolean not null default true,  -- un contributo pubblico si pubblica salvo scelta contraria
    note                  text,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    deleted_at            timestamp,
    check ((received_on is null) = (received_cents is null)),
    primary key (tenant_id, id),
    foreign key (tenant_id, practice_type_id) references practice_type (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, organization_id) references organization (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);
