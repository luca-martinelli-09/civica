-- 0003_persone.sql — Persone, famiglie e tutele, relazioni, campi personalizzati, documenti, modelli, consensi e firme.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table person (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    first_name            text not null,
    last_name             text not null,
    birth_date            date,
    sex                   text check (sex in ('F', 'M')),  -- solo ai fini del codice fiscale
    tax_code              text,  -- facoltativo: persone straniere senza CF
    birth_place           text,
    birth_country         char(2) check (birth_country ~ '^[A-Z]{2}$'),
    citizenship           char(2) check (citizenship ~ '^[A-Z]{2}$'),
    email                 text,
    phone                 text check (phone ~ '^\+[1-9][0-9]{6,14}$'),  -- E.164
    street                text,
    postal_code           text,
    city                  text,
    province              text,
    country               char(2) not null default 'IT' check (country ~ '^[A-Z]{2}$'),
    preferred_locale      text,
    created_at            timestamp not null default (now() at time zone 'utc'),
    archived_at           timestamp,
    deleted_at            timestamp,  -- ── Cestino: le persone eliminate restano ripristinabili per 30 giorni ──
    deleted_by_account_id uuid,
    merged_into_person_id uuid,
    deceased_on           date,
    -- Codice fiscale importato che non supera il controllo: si tiene com'è, da sistemare a mano.
    tax_code_status       text not null default 'valid' check (tax_code_status in ('valid', 'to_verify')),
    custom                jsonb not null default '{}'::jsonb,
    custom_special_enc    bytea,
    primary key (tenant_id, id),
    foreign key (tenant_id, deleted_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, merged_into_person_id) references person (tenant_id, id),
    constraint person_tax_code_check check ((tax_code ~ '^[A-Z0-9]{16}$') or ((tax_code_status = 'to_verify') and (tax_code ~ '^[A-Z0-9]{1,20}$')))
);
create unique index person_tax_code on person (tenant_id, tax_code) where (tax_code is not null);
create index person_last_first_name on person (tenant_id, lower(last_name), lower(first_name));
create index person_deleted on person (tenant_id, deleted_at) where (deleted_at is not null);
create index person_name_trgm on person using gin ((((first_name || ' ') || last_name)) gin_trgm_ops);
alter table account add constraint account_tenant_id_person_id_fkey foreign key (tenant_id, person_id) references person (tenant_id, id);

-- Tutela fra persone: esiste anche senza account (iscrizione allo sportello). L'account del
-- tutore vede il minore tramite questa relazione e i suoi permessi (§13.3.1).
create table guardianship (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    guardian_id             uuid not null,
    ward_id                 uuid not null,
    kind                    text not null default 'parent' check (kind in ('parent', 'legal_guardian', 'other')),
    can_view                boolean not null default true,
    can_enroll              boolean not null default true,
    can_pay                 boolean not null default true,
    receives_communications boolean not null default true,
    valid_from              date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to                date,  -- chiusa a 18 anni o da una limitazione della segreteria
    restriction_note        text,
    -- Può firmare e accettare per il minore; falso per i tutori con limitazioni (es. revoca),
    -- che non contano per le firme richieste.
    can_sign                boolean not null default true,
    end_reason              text check (end_reason in ('majority', 'restriction', 'death', 'other')),
    check (guardian_id <> ward_id),
    constraint guardianship_check1 check ((valid_to is null) or (valid_to >= valid_from)),
    primary key (tenant_id, id),
    foreign key (tenant_id, guardian_id) references person (tenant_id, id),
    foreign key (tenant_id, ward_id) references person (tenant_id, id),
    constraint guardianship_end_reason check ((valid_to is null) = (end_reason is null))
);
create unique index guardianship_active on guardianship (tenant_id, guardian_id, ward_id) where (valid_to is null);
create index guardianship_ward on guardianship (tenant_id, ward_id);

-- ── Note datate della persona ──
create table person_note (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    person_id         uuid not null,
    author_account_id uuid,
    body              text not null check (length(trim(both from body)) > 0),
    -- staff: chi vede la persona; author: solo chi l'ha scritta (`role` arriva con i ruoli per ambito)
    visibility        text not null default 'staff',
    pinned            boolean not null default false,
    created_at        timestamp not null default (now() at time zone 'utc'),
    updated_at        timestamp,
    role_id           uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id) on delete cascade,
    foreign key (tenant_id, author_account_id) references account (tenant_id, id) on delete set null (author_account_id),
    foreign key (tenant_id, role_id) references role (tenant_id, id),
    constraint person_note_visibility_check check ((visibility in ('staff', 'author', 'role')) and ((visibility = 'role') = (role_id is not null)))
);
create index person_note_person on person_note (tenant_id, person_id, created_at desc);

create table person_merge (
    tenant_id            uuid not null default app_tenant() references platform.tenant (id),
    id                   uuid not null default uuidv7(),
    kept_person_id       uuid not null,
    merged_person_id     uuid not null,
    resolution           jsonb not null,
    operation_id         uuid not null,
    merged_by_account_id uuid,
    merged_at            timestamp not null default (now() at time zone 'utc'),
    undo_until           timestamp not null,
    undone_at            timestamp,
    undone_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, kept_person_id) references person (tenant_id, id),
    foreign key (tenant_id, merged_person_id) references person (tenant_id, id)
);

-- Coppie segnalate come "non sono la stessa persona": escluse dai possibili doppioni.
create table person_not_duplicate (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    person_id       uuid not null,
    other_person_id uuid not null,
    by_account_id   uuid,
    created_at      timestamp not null default (now() at time zone 'utc'),
    check (person_id < other_person_id),
    primary key (tenant_id, person_id, other_person_id),
    foreign key (tenant_id, person_id) references person (tenant_id, id) on delete cascade,
    foreign key (tenant_id, other_person_id) references person (tenant_id, id) on delete cascade
);

create table relationship_type (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    code                   text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n              jsonb not null check (i18n_ok(name_i18n)),
    min_age                smallint check ((min_age >= 0) and (min_age <= 120)),
    -- sotto questa età serve l'autorizzazione di un tutore che può firmare
    guardian_consent_under smallint check ((guardian_consent_under >= 0) and (guardian_consent_under <= 18)),
    active                 boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table person_relationship (
    tenant_id                  uuid not null default app_tenant() references platform.tenant (id),
    id                         uuid not null default uuidv7(),
    relationship_type_id       uuid not null,
    person_id                  uuid not null,
    section_id                 uuid,
    valid_from                 date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to                   date,
    guardian_consent_person_id uuid,  -- tutore che ha autorizzato un minore, e quando
    guardian_consent_at        timestamp,
    note                       text,
    custom                     jsonb not null default '{}'::jsonb check (jsonb_typeof(custom) = 'object'),
    check ((valid_to is null) or (valid_to >= valid_from)),
    primary key (tenant_id, id),
    foreign key (tenant_id, relationship_type_id) references relationship_type (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, section_id) references section (tenant_id, id),
    foreign key (tenant_id, guardian_consent_person_id) references person (tenant_id, id)
);
create index person_relationship_person on person_relationship (tenant_id, person_id);

create table organization (
    tenant_id          uuid not null default app_tenant() references platform.tenant (id),
    id                 uuid not null default uuidv7(),
    name               text not null check (length(trim(both from name)) > 0),
    kind               text,  -- Comune, azienda, parrocchia, associazione… (diventerà un elenco di opzioni in F2)
    tax_code           text,
    vat_number         text,
    sdi_code           text,
    pec                text,
    email              text,
    phone              text,
    address            text,
    custom             jsonb not null default '{}'::jsonb,
    created_at         timestamp not null default (now() at time zone 'utc'),
    custom_special_enc bytea,
    primary key (tenant_id, id)
);
create index organization_name on organization (tenant_id, lower(name));

create table relation_type (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    code              text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n         jsonb not null check (i18n_ok(name_i18n)),
    target            text not null check (target in ('person', 'organization')),
    -- chi sta dal lato di partenza: una persona (person_relation) o un'organizzazione (organization_relation)
    source            text not null default 'person' check (source in ('person', 'organization')),
    requires_document boolean not null default false,
    active            boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table person_relation (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    relation_type_id        uuid not null,
    person_id               uuid not null,
    related_person_id       uuid,
    related_organization_id uuid,
    role                    text,  -- ruolo nella relazione (es. referente, presidente)
    valid_from              date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to                date,
    note                    text,
    check (num_nonnulls(related_person_id, related_organization_id) = 1),
    constraint person_relation_check1 check (related_person_id is distinct from person_id),
    constraint person_relation_check2 check ((valid_to is null) or (valid_to >= valid_from)),
    primary key (tenant_id, id),
    foreign key (tenant_id, relation_type_id) references relation_type (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, related_person_id) references person (tenant_id, id),
    foreign key (tenant_id, related_organization_id) references organization (tenant_id, id)
);
create index person_relation_person on person_relation (tenant_id, person_id);
create index person_relation_related on person_relation (tenant_id, related_person_id);

create table organization_relation (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    relation_type_id        uuid not null,
    organization_id         uuid not null,
    related_organization_id uuid not null,
    role                    text,
    valid_from              date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to                date,
    note                    text,
    check (organization_id <> related_organization_id),
    check (valid_to is null or valid_to >= valid_from),
    primary key (tenant_id, id),
    foreign key (tenant_id, relation_type_id) references relation_type (tenant_id, id),
    foreign key (tenant_id, organization_id) references organization (tenant_id, id),
    foreign key (tenant_id, related_organization_id) references organization (tenant_id, id)
);
create index organization_relation_organization on organization_relation (tenant_id, organization_id);
create index organization_relation_related on organization_relation (tenant_id, related_organization_id);

-- Recapiti di una persona o di un'organizzazione (più per ciascuno, in ordine di `position`)
create table contact_point (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    person_id       uuid,
    organization_id uuid,
    kind            text not null check (kind in ('email', 'phone', 'pec', 'website', 'social', 'other')),
    value           text not null check (length(trim(value)) > 0),
    label           text,
    position        integer not null default 0,
    check (num_nonnulls(person_id, organization_id) = 1),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id) on delete cascade,
    foreign key (tenant_id, organization_id) references organization (tenant_id, id) on delete cascade
);
create index contact_point_person on contact_point (tenant_id, person_id);
create index contact_point_organization on contact_point (tenant_id, organization_id);

-- Storico dei contatti: chi è stato sentito, da chi, con quale mezzo (la FK verso `task` è nella 0008)
create table contact_log (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    contacted_on          date not null default ((now() at time zone 'Europe/Rome')::date),
    by_person_id          uuid,
    channel               text not null,
    subject               text not null check (length(trim(subject)) > 0),
    outcome               text,
    task_id               uuid,
    created_by_account_id uuid,
    created_at            timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    foreign key (tenant_id, by_person_id) references person (tenant_id, id)
);
create index contact_log_day on contact_log (tenant_id, contacted_on desc);

create table contact_log_party (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    contact_log_id  uuid not null,
    person_id       uuid,
    organization_id uuid,
    check (num_nonnulls(person_id, organization_id) = 1),
    primary key (tenant_id, id),
    foreign key (tenant_id, contact_log_id) references contact_log (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, organization_id) references organization (tenant_id, id)
);
create unique index contact_log_party_person on contact_log_party (tenant_id, contact_log_id, person_id) where person_id is not null;
create unique index contact_log_party_organization on contact_log_party (tenant_id, contact_log_id, organization_id) where organization_id is not null;

create table custom_field_group (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    code              text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    -- per ora le persone; le altre entità con `custom` arrivano con le loro fasi
    entity            text not null default 'person' check (entity in ('person', 'organization', 'relationship', 'asset')),
    name_i18n         jsonb not null check (i18n_ok(name_i18n)),
    sort              integer not null default 0,
    active            boolean not null default true,
    asset_category_id uuid,  -- vuota = il gruppo vale per i beni di ogni categoria
    primary key (tenant_id, id),
    unique (tenant_id, code),
    check ((asset_category_id is null) or (entity = 'asset'))
);

create table custom_field_def (
    tenant_id      uuid not null default app_tenant() references platform.tenant (id),
    id             uuid not null default uuidv7(),
    group_id       uuid not null,
    key            text not null check (key ~ '^[a-z][a-z0-9_]*$'),
    label_i18n     jsonb not null check (i18n_ok(label_i18n)),
    help_i18n      jsonb,
    type           text not null check (type in ('text', 'long_text', 'number', 'date', 'boolean', 'choice', 'multi_choice')),
    option_list_id uuid,
    required       boolean not null default false,
    -- common: chi vede la persona; restricted: solo i ruoli indicati; special (art. 9): permesso
    -- health_data.read e uno dei ruoli indicati, ogni lettura registrata
    privacy_class  text not null default 'common' check (privacy_class in ('common', 'restricted', 'special')),
    read_roles     jsonb not null default '[]'::jsonb check (jsonb_typeof(read_roles) = 'array'),
    sort           integer not null default 0,
    active         boolean not null default true,
    check ((type in ('choice', 'multi_choice')) = (option_list_id is not null)),
    primary key (tenant_id, id),
    unique (tenant_id, key),
    foreign key (tenant_id, group_id) references custom_field_group (tenant_id, id) on delete cascade
);

create table option_list (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    id        uuid not null default uuidv7(),
    code      text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n jsonb not null check (i18n_ok(name_i18n)),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);
alter table custom_field_def add constraint custom_field_def_tenant_id_option_list_id_fkey foreign key (tenant_id, option_list_id) references option_list (tenant_id, id);

create table option_item (
    tenant_id      uuid not null default app_tenant() references platform.tenant (id),
    id             uuid not null default uuidv7(),
    option_list_id uuid not null,
    code           text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    label_i18n     jsonb not null check (i18n_ok(label_i18n)),
    sort           integer not null default 0,
    active         boolean not null default true,
    attrs          jsonb not null default '{}'::jsonb,
    primary key (tenant_id, id),
    unique (tenant_id, option_list_id, code),
    foreign key (tenant_id, option_list_id) references option_list (tenant_id, id) on delete cascade
);

create table document_type (
    tenant_id          uuid not null default app_tenant() references platform.tenant (id),
    id                 uuid not null default uuidv7(),
    code               text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n          jsonb not null check (i18n_ok(name_i18n)),
    has_expiry         boolean not null default true,
    -- special: il contenuto è un dato sanitario; scadenza e semaforo restano visibili allo staff
    privacy_class      text not null default 'common' check (privacy_class in ('common', 'special')),
    needs_verification boolean not null default false,
    -- avvisi N giorni prima della scadenza (0 = il giorno stesso)
    reminder_days      jsonb not null default '[30, 15, 0]'::jsonb check (jsonb_typeof(reminder_days) = 'array'),
    active             boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

-- certificati medici (dati sanitari), casellario, patentini…
create table person_document (
    -- certificati medici (dati sanitari), casellario, patentini…
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    person_id              uuid not null,
    issued_on              date,
    expires_on             date,
    file_key               text,
    status                 text not null default 'uploaded' check (status in ('uploaded', 'verified', 'rejected')),
    rejection_reason       text,
    uploaded_by_account_id uuid,
    verified_by_account_id uuid,
    verified_at            timestamp,
    created_at             timestamp not null default (now() at time zone 'utc'),
    document_type_id       uuid not null,
    attrs                  jsonb not null default '{}'::jsonb,
    check ((expires_on is null) or (issued_on is null) or (expires_on >= issued_on)),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, uploaded_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, verified_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, document_type_id) references document_type (tenant_id, id)
);
create index person_document_expiry on person_document (tenant_id, expires_on) where (status <> 'rejected');
create index person_document_person on person_document (tenant_id, person_id);

-- Il file di un documento della persona (certificato, documento d'identità, modulo firmato): uno
-- per documento, caricato dal back-office o dal portale. Per i tipi «particolari» (art. 9) i byte
-- sono cifrati con la chiave dell'ente. Niente trigger d'audit: i byte non vanno nel registro;
-- caricamenti e letture lasciano un evento e, per i particolari, una riga di lettura.
create table person_document_file (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    person_document_id     uuid not null,
    file_name              text not null check ((length(file_name) >= 1) and (length(file_name) <= 200)),
    content_type           text not null,
    size_bytes             integer not null check (size_bytes > 0),
    sha256                 text not null,
    encrypted              boolean not null,
    path                   text not null,  -- file cifrato sul disco di Laravel (files.rs)
    uploaded_by_account_id uuid,
    created_at             timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, person_document_id),
    foreign key (tenant_id, person_document_id) references person_document (tenant_id, id) on delete cascade,
    foreign key (tenant_id, uploaded_by_account_id) references account (tenant_id, id)
);

-- avvisi già mandati: uno per documento e per giorno di anticipo
create table document_reminder (
    tenant_id          uuid not null default app_tenant() references platform.tenant (id),
    person_document_id uuid not null,
    days_before        integer not null,
    sent_at            timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, person_document_id, days_before),
    foreign key (tenant_id, person_document_id) references person_document (tenant_id, id) on delete cascade
);

create table document_template (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    code                    text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    kind                    text not null check (kind in ('receipt', 'membership_card', 'ticket', 'letter', 'loan', 'certificate', 'tax_summary', 'layout', 'email_layout', 'email')),
    version                 integer not null check (version > 0),
    locale                  text not null default 'it',
    name                    text not null check (name <> ''),
    paper                   text check (paper in ('a4', 'a6', 'cr80')),
    html                    text not null,  -- MiniJinja: corpo della pagina con il suo <style>
    created_at              timestamp not null default (now() at time zone 'utc'),
    created_by_account_id   uuid,
    guardian_signature_rule text check (guardian_signature_rule in ('one', 'one_with_declaration', 'both')),
    -- Campi da compilare all'emissione (4/11/2026): un modello di lettera o di attestato dichiara i dati
    -- che non stanno nel gestionale (scuola, classe, dirigente…). Si scrivono quando lo si emette e il
    -- testo li usa come `{{ campi.<chiave> }}`. Ogni versione ha i suoi.
    fields                  jsonb not null default '[]'::jsonb check (jsonb_typeof(fields) = 'array'),
    parent_code             text check (parent_code ~ '^[a-z0-9][a-z0-9_-]*$'),
    subject                 text,
    description             text,
    primary key (tenant_id, id),
    unique (tenant_id, code, locale, version),
    constraint document_template_paper_or_parent check (case
    when (kind in ('email', 'email_layout')) then (paper is null)
    else ((paper is not null) or (parent_code is not null))
end),
    constraint document_template_subject check ((kind = 'email') = (subject is not null))
);

create table issued_document (
    tenant_id            uuid not null default app_tenant() references platform.tenant (id),
    id                   uuid not null default uuidv7(),
    document_template_id uuid not null,
    person_id            uuid,
    -- dati con cui è stato composto: il PDF si rifà identico dalla stessa versione del modello
    data                 jsonb not null,
    verification_code    text not null,
    issued_at            timestamp not null default (now() at time zone 'utc'),
    issued_by_account_id uuid,
    primary key (tenant_id, id),
    unique (tenant_id, verification_code),
    foreign key (tenant_id, document_template_id) references document_template (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);
create index issued_document_tenant_id_person_id_idx on issued_document (tenant_id, person_id);

create table guardian_signature (
    tenant_id            uuid not null default app_tenant() references platform.tenant (id),
    id                   uuid not null default uuidv7(),
    person_id            uuid not null,  -- il minore e il tutore che firma
    guardian_id          uuid not null,
    subject_table        text not null check (subject_table in ('enrollment', 'notice', 'issued_document')),
    subject_id           uuid not null,
    declaration          boolean not null default false,  -- con un solo tutore: dichiara che l'altro è d'accordo
    signed_at            timestamp not null default (now() at time zone 'utc'),
    signed_by_account_id uuid default app_setting_uuid('app.account_id'),
    channel              text not null default 'desk' check (channel in ('desk', 'online')),
    primary key (tenant_id, id),
    constraint guardian_signature_tenant_id_subject_table_subject_id_guard_key unique (tenant_id, subject_table, subject_id, guardian_id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, guardian_id) references person (tenant_id, id)
);

-- solo inserimenti: una revoca è una nuova riga con granted = false
create table consent (
    -- solo inserimenti: una revoca è una nuova riga con granted = false
    tenant_id           uuid not null default app_tenant() references platform.tenant (id),
    id                  uuid not null default uuidv7(),
    person_id           uuid not null,
    notice_id           uuid not null,
    granted             boolean not null,
    recorded_at         timestamp not null default (now() at time zone 'utc'),
    given_by_account_id uuid,  -- il tutore, per i minori
    channel             text not null check (channel in ('online', 'desk', 'paper_import')),
    ip                  inet,
    user_agent          text,
    given_by_person_id  uuid,
    declaration         boolean not null default false,
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, given_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, given_by_person_id) references person (tenant_id, id)
);
create index consent_person on consent (tenant_id, person_id, notice_id, recorded_at desc);

create table consistency_check (
    tenant_id    uuid not null default app_tenant() references platform.tenant (id),
    id           uuid not null default uuidv7(),
    code         text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n    jsonb not null check (i18n_ok(name_i18n)),
    -- contesto della condizione; gli altri (iscrizione, rata, presenza…) arrivano con le loro fasi
    entity       text not null default 'person' check (entity = 'person'),
    condition    jsonb not null,
    params       jsonb not null default '{}'::jsonb check (jsonb_typeof(params) = 'object'),
    severity     text not null default 'warn' check (severity in ('info', 'warn', 'approval', 'block')),
    enforce_on   jsonb not null default '[]'::jsonb check ((jsonb_typeof(enforce_on) = 'array') and (enforce_on <@ '["enrollment", "attendance", "booking", "payment", "refund", "register", "document"]'::jsonb)),
    message_i18n jsonb not null default '{}'::jsonb,
    active       boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table standing_group (
    tenant_id        uuid not null default app_tenant() references platform.tenant (id),
    id               uuid not null default uuidv7(),
    code             text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    section_id       uuid not null,
    name_i18n        jsonb not null check (i18n_ok(name_i18n)),
    position_list_id uuid,
    active           boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, code),
    foreign key (tenant_id, section_id) references section (tenant_id, id),
    foreign key (tenant_id, position_list_id) references option_list (tenant_id, id)
);
alter table role_assignment add constraint role_assignment_tenant_id_standing_group_id_fkey foreign key (tenant_id, standing_group_id) references standing_group (tenant_id, id);

create table standing_group_membership (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    standing_group_id uuid not null,
    person_id         uuid not null,
    position          text,
    valid_from        date not null default ((now() at time zone 'Europe/Rome')::date),
    valid_to          date,
    check ((valid_to is null) or (valid_to >= valid_from)),
    primary key (tenant_id, id),
    foreign key (tenant_id, standing_group_id) references standing_group (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);
create unique index standing_group_membership_current on standing_group_membership (tenant_id, standing_group_id, person_id) where (valid_to is null);

-- FSN, EPS, reti nazionali APS
create table affiliation_body (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),  -- FSN, EPS, reti nazionali APS
    id        uuid not null default uuidv7(),
    code      text not null,
    name      text not null,
    kind      text not null check (kind in ('fsn', 'dsa', 'eps', 'national_network', 'other')),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table document_request (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    person_id               uuid not null,
    enrollment_id           uuid,
    -- l'attestato di frequenza di un'iscrizione, o il riepilogo per il 730 di un anno
    kind                    text not null default 'attendance_certificate' check (kind in ('attendance_certificate', 'tax_summary')),
    year                    smallint,
    purpose                 text,
    status                  text not null default 'requested' check (status in ('requested', 'approved', 'rejected')),
    rejection_reason        text,
    issued_document_id      uuid,
    requested_by_account_id uuid not null,
    decided_by_account_id   uuid,
    decided_at              timestamp,
    created_at              timestamp not null default (now() at time zone 'utc'),
    check ((status <> 'rejected') or (rejection_reason is not null)),
    constraint document_request_year check ((kind = 'tax_summary') = (year is not null)),
    constraint document_request_check1 check ((status <> 'approved') or (issued_document_id is not null)),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, issued_document_id) references issued_document (tenant_id, id),
    foreign key (tenant_id, requested_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, decided_by_account_id) references account (tenant_id, id)
);
-- una sola richiesta uguale (anche nello scopo) in attesa: la seconda, un doppio clic o una ripetizione, è rifiutata
create unique index document_request_pending on document_request (tenant_id, person_id, kind, coalesce(enrollment_id, '00000000-0000-0000-0000-000000000000'::uuid), coalesce(year, 0), coalesce(purpose, '')) where (status = 'requested');
create index document_request_open on document_request (tenant_id, created_at) where (status = 'requested');

create function merge_person_refs(kept uuid, merged uuid) returns void
    language plpgsql security definer set search_path = public, pg_temp
    as $$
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
end $$;

create function document_template_frozen() returns trigger
    language plpgsql
    as $$
begin
    if (to_jsonb(new) - 'description') is distinct from (to_jsonb(old) - 'description') then
        raise exception 'una versione del modello non si modifica: se ne pubblica una nuova'
            using errcode = 'check_violation';
    end if;
    return new;
end $$;

create trigger frozen
    before update
    on document_template
    for each row
    execute function document_template_frozen();
