-- 0006_spazi_e_prenotazioni.sql — Spazi, chiusure e occupazioni, tariffe e periodi, prenotazioni, carnet, ingressi.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table space (
    tenant_id          uuid not null default app_tenant() references platform.tenant (id),
    id                 uuid not null default uuidv7(),
    section_id         uuid not null,
    parent_space_id    uuid,
    code               text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n          jsonb not null check (i18n_ok(name_i18n)),
    capacity           integer check (capacity > 0),
    active             boolean not null default true,
    created_at         timestamp not null default (now() at time zone 'utc'),
    party_min          integer check (party_min > 0),
    party_max          integer check (party_max > 0),
    opening_hours      jsonb check (jsonb_typeof(opening_hours) = 'object'),
    booking_rules      jsonb check (jsonb_typeof(booking_rules) = 'object'),
    booking_form       jsonb not null default '{}'::jsonb,
    booking_access     text not null default 'registered' check (booking_access in ('public', 'registered', 'members')),
    booking_condition  jsonb check (jsonb_typeof(booking_condition) = 'object'),
    shared_capacity    integer check (shared_capacity > 0),
    price_list_id      uuid,
    -- Periodi di apertura e di chiusura degli spazi (7/11/2026), per gli spazi usati come biglietteria
    -- (museo, parcheggio). L'orario normale dello spazio resta; un periodo di apertura lo sostituisce
    -- nei giorni che copre, con le sue fasce (durata del turno, capienza e tariffario per fascia), e
    -- un periodo di chiusura toglie i turni. Le date valgono con l'anno o ogni anno (`yearly`: conta
    -- solo giorno e mese, anche a cavallo d'anno). Fra più periodi vince il primo in elenco (`sort`).
    closed_on_holidays boolean not null default false,
    -- Prenotazioni e biglietteria (7/11/2026): spazi ed eventi in un solo motore. Lo spazio prende la
    -- tipologia (solo per mostrarlo: sala, campo, museo, visita, evento…), descrizione e luogo, lo
    -- stato di prenotazione al posto di «prenotabile» (bozza, attivo, concluso, annullato) e i tag;
    -- anche le prenotazioni hanno i tag. I webhook delle prenotazioni portano tag, tipologia e codice
    -- dello spazio, e si filtrano anche su quelli.
    kind               text not null default 'room' check (kind in ('room', 'court', 'museum', 'tour', 'event', 'parking', 'restaurant', 'other')),
    description        text,
    location           text,
    tags               jsonb not null default '[]'::jsonb check (jsonb_typeof(tags) = 'array'),
    booking_status     text not null default 'draft' check (booking_status in ('draft', 'published', 'hidden', 'closed', 'cancelled')),
    codes_per_person   boolean not null default false,
    check ((parent_space_id is null) or (parent_space_id <> id)),
    primary key (tenant_id, id),
    unique (tenant_id, code),
    foreign key (tenant_id, section_id) references section (tenant_id, id),
    foreign key (tenant_id, parent_space_id) references space (tenant_id, id),
    constraint space_check1 check ((party_min is null) or (party_max is null) or (party_min <= party_max)),
    foreign key (tenant_id, price_list_id) references price_list (tenant_id, id)
);
alter table offer_schedule add constraint offer_schedule_tenant_id_space_id_fkey foreign key (tenant_id, space_id) references space (tenant_id, id);

create table space_closure (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    space_id              uuid not null,
    starts_at             timestamp not null,
    ends_at               timestamp not null,
    constraint space_closure_period_check check (starts_at < ends_at),
    reason                text not null check (length(trim(both from reason)) > 0),
    created_by_account_id uuid,
    created_at            timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    foreign key (tenant_id, space_id) references space (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table space_occupation (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    space_id        uuid not null,
    starts_at       timestamp not null,
    ends_at         timestamp not null,
    constraint space_occupation_period_check check (starts_at < ends_at),
    source          text not null check (source in ('occurrence', 'booking', 'event', 'closure', 'shared')),
    source_id       uuid not null,
    origin_space_id uuid not null,  -- lo spazio richiesto: le righe dei sottospazi lo ripetono
    primary key (tenant_id, id),
    constraint space_occupation_tenant_id_space_id_period_excl exclude using gist (tenant_id with =, space_id with =, tsrange(starts_at, ends_at) with &&),
    foreign key (tenant_id, space_id) references space (tenant_id, id),
    foreign key (tenant_id, origin_space_id) references space (tenant_id, id)
);
create index space_occupation_tenant_id_source_source_id_idx on space_occupation (tenant_id, source, source_id);

create table space_rate (
    tenant_id           uuid not null default app_tenant() references platform.tenant (id),
    id                  uuid not null default uuidv7(),
    space_id            uuid not null,
    code                text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    label               text not null check (length(trim(both from label)) > 0),
    -- per_slot: amount_cents a orario prenotato; per_person: amount_cents a persona
    pricing_mode        text not null check (pricing_mode in ('per_slot', 'per_person', 'formula')),
    amount_cents        bigint not null check (amount_cents >= 0),
    days                jsonb check (jsonb_typeof(days) = 'array'),  -- fascia in cui vale: giorni e ore (vuoti = sempre); vince la prima per ordine
    from_time           time without time zone,
    to_time             time without time zone,
    sort                smallint not null default 0,
    revenue_nature_code text not null default 'specific_consideration' references platform.revenue_nature (code),
    condition           jsonb,
    formula             text,
    max_amount_cents    bigint check (max_amount_cents >= 0),
    version             integer not null default 1,
    retired_at          timestamp,
    primary key (tenant_id, id),
    foreign key (tenant_id, space_id) references space (tenant_id, id) on delete cascade,
    check ((pricing_mode = 'formula') = (formula is not null))
);
create unique index space_rate_live_code on space_rate (tenant_id, space_id, code) where (retired_at is null);

create table space_period (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    space_id      uuid not null,
    code          text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name          text not null check (length(trim(both from name)) > 0),
    kind          text not null check (kind in ('open', 'closed')),
    starts_on     date not null,
    ends_on       date not null,
    yearly        boolean not null default false,
    -- come l'orario dello spazio, con le fasce come oggetti: {"mo": [{"from", "to", "minutes",
    -- "capacity", "price_list"}]}
    hours         jsonb not null default '{}'::jsonb check (jsonb_typeof(hours) = 'object'),
    price_list_id uuid,
    sort          smallint not null default 0,
    check (yearly or (ends_on >= starts_on)),
    primary key (tenant_id, id),
    unique (tenant_id, space_id, code),
    foreign key (tenant_id, space_id) references space (tenant_id, id) on delete cascade,
    foreign key (tenant_id, price_list_id) references price_list (tenant_id, id)
);

create table booking (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    space_id              uuid not null,
    person_id             uuid not null,
    starts_at             timestamp not null,
    ends_at               timestamp not null,
    party_size            integer not null default 1 check (party_size > 0),
    status                text not null default 'held' check (status in ('held', 'pending', 'confirmed', 'waitlist', 'rejected', 'cancelled', 'no_show')),
    hold_expires_at       timestamp,
    rate_applied          jsonb,
    charge_id             uuid,
    cancel_reason         text,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    answers               jsonb not null default '{}'::jsonb,
    attendees             jsonb not null default '[]'::jsonb,
    code                  text check (code ~ '^[A-Z0-9]{12}$'),
    payment_method        text check (payment_method in ('online', 'on_site')),
    needs_approval        boolean not null default false,
    link_origin           text,
    -- Ingresso con la prenotazione (7/11/2026), come un biglietto: il codice nel QR si legge
    -- all'ingresso e la prenotazione risulta entrata.
    checked_in_at         timestamp,
    tags                  jsonb not null default '[]'::jsonb check (jsonb_typeof(tags) = 'array'),
    check (ends_at > starts_at),
    primary key (tenant_id, id),
    foreign key (tenant_id, space_id) references space (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, charge_id) references charge (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);
create index booking_tenant_id_status_hold_expires_at_idx on booking (tenant_id, status, hold_expires_at);
create index booking_tenant_id_space_id_starts_at_idx on booking (tenant_id, space_id, starts_at);
create unique index booking_code on booking (tenant_id, code) where (code is not null);

create table booking_participant (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    booking_id      uuid not null,
    person_id       uuid not null,
    share_charge_id uuid,
    created_at      timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, booking_id, person_id),
    foreign key (tenant_id, booking_id) references booking (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, share_charge_id) references charge (tenant_id, id)
);

create table booking_pass (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    booking_id uuid not null,
    seq        smallint not null check (seq > 0),
    code       text not null check (code ~ '^[A-Z0-9]{12}$'),
    holder     text not null,
    primary key (tenant_id, id),
    unique (tenant_id, code),
    unique (tenant_id, booking_id, seq),
    foreign key (tenant_id, booking_id) references booking (tenant_id, id) on delete cascade
);

create table pass (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    enrollment_id uuid not null,
    person_id     uuid not null,
    units_total   integer check (units_total > 0),
    valid_from    date not null,
    valid_to      date not null,
    space_ids     jsonb not null default '[]'::jsonb check (jsonb_typeof(space_ids) = 'array'),
    created_at    timestamp not null default (now() at time zone 'utc'),
    check (valid_to >= valid_from),
    primary key (tenant_id, id),
    unique (tenant_id, enrollment_id),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);

create table pass_use (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    pass_id    uuid not null,
    booking_id uuid not null,
    units      smallint not null default 1 check (units > 0),
    used_at    timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, booking_id),
    foreign key (tenant_id, pass_id) references pass (tenant_id, id),
    foreign key (tenant_id, booking_id) references booking (tenant_id, id)
);

create table checkin_list (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    space_id      uuid not null,
    code          text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name          text not null check (length(trim(both from name)) > 0),
    allow_offline boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, space_id, code),
    foreign key (tenant_id, space_id) references space (tenant_id, id) on delete cascade
);

create table checkin_access (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    checkin_list_id       uuid not null,
    label                 text not null check (length(trim(both from label)) > 0),
    code_hash             bytea not null,
    valid_from            timestamp not null default (now() at time zone 'utc'),
    valid_until           timestamp not null,
    created_by_account_id uuid,
    revoked_at            timestamp,
    check (valid_until > valid_from),
    primary key (tenant_id, id),
    unique (tenant_id, code_hash),
    foreign key (tenant_id, checkin_list_id) references checkin_list (tenant_id, id) on delete cascade,
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table checkin (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    checkin_list_id   uuid not null,
    booking_id        uuid not null,
    at                timestamp not null default (now() at time zone 'utc'),
    by_account_id     uuid,
    checkin_access_id uuid,
    device_id         text,  -- passaggi registrati senza rete: dispositivo e momento del caricamento
    synced_at         timestamp,
    -- `duplicate`: lo stesso biglietto passato due volte (da due dispositivi senza rete)
    conflict          text check (conflict = 'duplicate'),
    booking_pass_id   uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, checkin_list_id) references checkin_list (tenant_id, id) on delete cascade,
    foreign key (tenant_id, booking_id) references booking (tenant_id, id),
    foreign key (tenant_id, by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, checkin_access_id) references checkin_access (tenant_id, id),
    foreign key (tenant_id, booking_pass_id) references booking_pass (tenant_id, id) on delete cascade
);
create unique index checkin_once on checkin (tenant_id, checkin_list_id, booking_id) where ((conflict is null) and (booking_pass_id is null));
create unique index checkin_pass_once on checkin (tenant_id, checkin_list_id, booking_pass_id) where ((conflict is null) and (booking_pass_id is not null));

-- Webhook in entrata (7/11/2026): un link segreto che un dispositivo chiama (un lettore QR o NFC
-- all'ingresso) per fare un'azione nel gestionale; per ora far passare una prenotazione da una
-- lista d'ingresso. Del link si salva solo l'hash: si mostra una volta sola. Le azioni sono
-- pensate per crescere (`action`).
create table inbound_hook (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    name            text not null check (length(trim(both from name)) > 0),
    token_hash      bytea not null unique,
    action          text not null check (action = 'checkin'),
    checkin_list_id uuid,
    active          boolean not null default true,
    created_at      timestamp not null default (now() at time zone 'utc'),
    last_used_at    timestamp,
    uses            integer not null default 0,
    check ((action <> 'checkin') or (checkin_list_id is not null)),
    primary key (tenant_id, id),
    foreign key (tenant_id, checkin_list_id) references checkin_list (tenant_id, id) on delete cascade
);
