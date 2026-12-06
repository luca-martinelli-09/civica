-- 0009_inventario.sql — Beni, categorie, scorte, prestiti, revisioni, inventari e richieste.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table asset_category (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    code                   text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n              jsonb not null check (i18n_ok(name_i18n)),
    -- `item` bene singolo con matricola, `stock` articolo a quantità per variante
    mode                   text not null default 'item' check (mode in ('item', 'stock')),
    variant_option_list_id uuid,
    active                 boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, code),
    foreign key (tenant_id, variant_option_list_id) references option_list (tenant_id, id)
);
alter table custom_field_group add constraint custom_field_group_tenant_id_asset_category_id_fkey foreign key (tenant_id, asset_category_id) references asset_category (tenant_id, id);

create table asset (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    asset_category_id uuid not null,
    section_id        uuid not null,
    code              text not null check (code ~ '^[A-Z0-9][A-Z0-9-]*$'),
    name              text not null check (length(trim(both from name)) > 0),
    serial_number     text,
    location          text,
    status            text not null default 'available',
    condition         text not null default 'good',
    custom            jsonb not null default '{}'::jsonb check (jsonb_typeof(custom) = 'object'),
    acquisition       jsonb,  -- provenienza: `{"kind": "purchase|donation|grant", "supplier", "date", "value_cents"}`
    value_cents       bigint check (value_cents >= 0),
    disposed_on       date,
    disposal_reason   text,
    created_at        timestamp not null default (now() at time zone 'utc'),
    accessories       jsonb not null default '[]'::jsonb check (jsonb_typeof(accessories) = 'array'),
    primary key (tenant_id, id),
    unique (tenant_id, code),
    foreign key (tenant_id, asset_category_id) references asset_category (tenant_id, id),
    foreign key (tenant_id, section_id) references section (tenant_id, id)
);
create index asset_tenant_id_location_idx on asset (tenant_id, location);

create table asset_stock (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    id                uuid not null default uuidv7(),
    asset_category_id uuid not null,
    section_id        uuid not null,
    -- codice dall'elenco delle varianti della categoria (la taglia); vuoto se non ha varianti
    variant           text not null default '',
    location          text not null default '',
    quantity_total    integer not null check (quantity_total >= 0),
    primary key (tenant_id, id),
    constraint asset_stock_tenant_id_asset_category_id_section_id_variant__key unique (tenant_id, asset_category_id, section_id, variant, location),
    foreign key (tenant_id, asset_category_id) references asset_category (tenant_id, id),
    foreign key (tenant_id, section_id) references section (tenant_id, id)
);

create table asset_loan (
    tenant_id           uuid not null default app_tenant() references platform.tenant (id),
    id                  uuid not null default uuidv7(),
    asset_id            uuid,
    asset_stock_id      uuid,
    quantity            integer not null default 1 check (quantity > 0),
    person_id           uuid,
    organization_id     uuid,
    -- codice dell'elenco `loan_kinds` (dotazione, comodato, noleggio, prestito temporaneo)
    kind                text not null,
    enrollment_id       uuid,
    starts_on           date not null default ((now() at time zone 'Europe/Rome')::date),
    due_on              date,
    returned_on         date,
    condition_out       text,
    condition_in        text,
    accessories         jsonb not null default '[]'::jsonb,
    deposit_charge_id   uuid,
    note                text,
    created_at          timestamp not null default (now() at time zone 'utc'),
    by_account_id       uuid,
    signed_received_on  date,
    -- Restituzione parziale: il bene rientra ma qualche accessorio no (la custodia, il bocchino).
    -- La consegna ricorda quelli mancanti, che restano negli avvisi finché non rientrano.
    accessories_missing jsonb not null default '[]'::jsonb,
    check ((asset_id is null) <> (asset_stock_id is null)),
    constraint asset_loan_check1 check ((asset_id is null) or (quantity = 1)),
    constraint asset_loan_check2 check ((person_id is null) <> (organization_id is null)),
    constraint asset_loan_check3 check ((due_on is null) or (due_on >= starts_on)),
    constraint asset_loan_check4 check ((returned_on is null) or (returned_on >= starts_on)),
    primary key (tenant_id, id),
    foreign key (tenant_id, asset_id) references asset (tenant_id, id),
    foreign key (tenant_id, asset_stock_id) references asset_stock (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, organization_id) references organization (tenant_id, id),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id),
    foreign key (tenant_id, deposit_charge_id) references charge (tenant_id, id),
    foreign key (tenant_id, by_account_id) references account (tenant_id, id)
);
create unique index asset_loan_open on asset_loan (tenant_id, asset_id) where ((returned_on is null) and (asset_id is not null));
create index asset_loan_tenant_id_person_id_idx on asset_loan (tenant_id, person_id) where (returned_on is null);

create table asset_maintenance (
    tenant_id   uuid not null default app_tenant() references platform.tenant (id),
    id          uuid not null default uuidv7(),
    asset_id    uuid not null,
    done_on     date not null,
    provider    text,
    cost_cents  bigint check (cost_cents >= 0),
    outcome     text,
    next_due    date,
    -- Promemoria delle revisioni dei beni: la revisione prevista nei prossimi 14 giorni (o passata)
    -- va, una volta sola, nell'email a chi gestisce l'inventario.
    reminded_on date,
    primary key (tenant_id, id),
    foreign key (tenant_id, asset_id) references asset (tenant_id, id) on delete cascade
);

create table inventory_session (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    location      text not null check (length(trim(both from location)) > 0),
    started_at    timestamp not null default (now() at time zone 'utc'),
    closed_at     timestamp,
    by_account_id uuid,
    note          text,
    primary key (tenant_id, id),
    foreign key (tenant_id, by_account_id) references account (tenant_id, id)
);

create table inventory_check (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    session_id uuid not null,
    asset_id   uuid,
    code       text not null,  -- il codice letto, anche di un bene non registrato
    result     text not null check (result in ('found', 'missing', 'changed', 'unregistered')),
    condition  text,
    at         timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, session_id, code),
    foreign key (tenant_id, session_id) references inventory_session (tenant_id, id) on delete cascade,
    foreign key (tenant_id, asset_id) references asset (tenant_id, id)
);

-- Foto e allegati di un bene dell'inventario (lo strumento, la divisa, la fattura d'acquisto):
-- più file per bene, PDF e immagini. Niente trigger d'audit: i byte non vanno nel registro.
create table asset_file (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    asset_id               uuid not null,
    file_name              text not null check ((length(file_name) >= 1) and (length(file_name) <= 200)),
    content_type           text not null,
    size_bytes             integer not null check (size_bytes > 0),
    path                   text not null,  -- file cifrato sul disco di Laravel (files.rs)
    uploaded_by_account_id uuid,
    created_at             timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    foreign key (tenant_id, asset_id) references asset (tenant_id, id) on delete cascade,
    foreign key (tenant_id, uploaded_by_account_id) references account (tenant_id, id)
);
create index asset_file_tenant_id_asset_id_idx on asset_file (tenant_id, asset_id);

-- Richieste di un bene dal portale: la famiglia chiede uno strumento (o una divisa) per sé o per un
-- figlio; la segreteria la segna come evasa (con la consegna) o rifiutata, con una nota.
create table loan_request (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    person_id               uuid not null,
    asset_category_id       uuid not null,
    note                    text check (length(note) <= 1000),
    status                  text not null default 'open' check (status in ('open', 'fulfilled', 'rejected')),
    decision_note           text check (length(decision_note) <= 1000),
    decided_at              timestamp,
    requested_by_account_id uuid,
    created_at              timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, asset_category_id) references asset_category (tenant_id, id),
    foreign key (tenant_id, requested_by_account_id) references account (tenant_id, id)
);
create index loan_request_tenant_id_status_idx on loan_request (tenant_id, status);
