-- 0004_soci_e_offerte.sql — Soci e tesseramento, tipi di offerta, offerte, opzioni e add-on, iscrizioni, regole e listini.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table membership_type (
    tenant_id        uuid not null default app_tenant() references platform.tenant (id),
    id               uuid not null default uuidv7(),
    legal_entity_id  uuid not null,
    code             text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n        jsonb not null check (i18n_ok(name_i18n)),
    period_kind      text not null default 'fixed' check (period_kind in ('fixed', 'rolling')),
    duration_months  integer not null default 12 constraint membership_type_duration_check check (duration_months > 0),
    -- mese-giorno: inizio del periodo fisso e giorno da cui la quota copre anche il periodo dopo
    fixed_start      text check (fixed_start ~ '^(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$'),
    rollover_day     text check (rollover_day ~ '^(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$'),
    categories       jsonb not null default '[]'::jsonb check (jsonb_typeof(categories) = 'array'),
    admission_mode   text not null default 'board_resolution' check (admission_mode in ('board_resolution', 'on_payment_with_ratification', 'delegated')),
    active           boolean not null default true,
    -- categorie dei soci minorenni e categoria proposta al compimento dei 18 anni
    minor_categories jsonb not null default '[]'::jsonb check (jsonb_typeof(minor_categories) = 'array'),
    adult_category   text,
    -- La quota associativa come incasso (4/11/2026): il tipo di tessera ha la sua quota, proposta quando
    -- si registra il pagamento; un pagamento con importo crea il periodo, l'addebito «Quota associativa»
    -- e l'incasso con la ricevuta, come in CiviCRM.
    fee_cents        bigint check (fee_cents >= 0),
    -- Categorie dei tipi di tessera con un nome (5/11/2026): `categories` resta l'elenco dei codici,
    -- che soci, listini e import già usano; `category_names` dà a ogni codice il nome da mostrare.
    category_names   jsonb not null default '{}'::jsonb check (jsonb_typeof(category_names) = 'object'),
    check ((period_kind = 'rolling') or (fixed_start is not null)),
    primary key (tenant_id, id),
    unique (tenant_id, legal_entity_id, code),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);

create table membership_status_rule (
    tenant_id          uuid not null default app_tenant() references platform.tenant (id),
    id                 uuid not null default uuidv7(),
    legal_entity_id    uuid not null,
    membership_type_id uuid,  -- vuoto = vale per tutti i tipi di tessera dell'entità
    code               text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    label_i18n         jsonb not null check (i18n_ok(label_i18n)),
    start_anchor       text check (start_anchor in ('application', 'admission', 'period_start', 'period_end')),
    start_offset_months integer not null default 0,
    start_offset_days   integer not null default 0,
    end_anchor         text check (end_anchor in ('application', 'admission', 'period_start', 'period_end')),
    end_offset_months  integer not null default 0,
    end_offset_days    integer not null default 0,
    is_manual          boolean not null default false,
    ends_membership    boolean not null default false,
    end_reason_code    text,
    counts_as_member   boolean not null default false,
    can_vote           boolean not null default false,
    portal_access      boolean not null default false,
    card_valid         boolean not null default false,
    renewal_reminders  boolean not null default true,
    sort               integer not null default 0,
    check (is_manual = (start_anchor is null)),
    constraint membership_status_rule_check1 check ((not ends_membership) or is_manual),
    constraint membership_status_rule_check2 check ((not ends_membership) or (end_reason_code is not null)),
    primary key (tenant_id, id),
    constraint membership_status_rule_tenant_id_legal_entity_id_membership_key unique nulls not distinct (tenant_id, legal_entity_id, membership_type_id, code),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, membership_type_id) references membership_type (tenant_id, id)
);

-- Libro soci.
create table membership (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    legal_entity_id         uuid not null,
    person_id               uuid not null,
    member_number           integer not null check (member_number > 0),
    category                text not null,
    admitted_on             date,
    admission_ref           text,
    application_id          uuid,
    ended_on                date,
    end_reason              text,
    end_ref                 text,
    admitted_year           smallint check ((admitted_year >= 1800) and (admitted_year <= 2200)),
    member_since_year       smallint check ((member_since_year >= 1800) and (member_since_year <= 2200)),
    membership_type_id      uuid,
    status_code             text,
    status_is_manual        boolean not null default false,
    custom                  jsonb not null default '{}'::jsonb,
    ratified_on             date,
    card_code               text,  -- rapporto associativo, nel QR; la verifica pubblica dice se la tessera vale oggi.
    check ((ended_on is null) = (end_reason is null)),
    constraint membership_check1 check ((ended_on is null) or (ended_on >= admitted_on)),
    primary key (tenant_id, id),
    unique (tenant_id, legal_entity_id, member_number),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    constraint membership_admission_known check ((admitted_on is not null) or (admitted_year is not null)),
    constraint membership_admission_year check ((admitted_on is null) or (admitted_year is null) or ((admitted_year)::numeric = extract(year from admitted_on))),
    foreign key (tenant_id, membership_type_id) references membership_type (tenant_id, id)
);
create unique index membership_active on membership (tenant_id, legal_entity_id, person_id) where (ended_on is null);
create unique index membership_card_code on membership (tenant_id, card_code) where (card_code is not null);

create table membership_period (
    tenant_id          uuid not null default app_tenant() references platform.tenant (id),
    id                 uuid not null default uuidv7(),
    membership_id      uuid not null,
    membership_type_id uuid not null,
    starts_on          date not null,
    ends_on            date not null,
    -- l'addebito della quota arriva con F4; per ora il periodo si registra a mano o da import
    source             text not null default 'manual' check (source in ('payment', 'manual', 'import')),
    created_at         timestamp not null default (now() at time zone 'utc'),
    charge_id          uuid,
    check (ends_on >= starts_on),
    primary key (tenant_id, id),
    foreign key (tenant_id, membership_id) references membership (tenant_id, id) on delete cascade,
    foreign key (tenant_id, membership_type_id) references membership_type (tenant_id, id)
);
create index membership_period_tenant_id_membership_id_ends_on_idx on membership_period (tenant_id, membership_id, ends_on desc);

create table membership_status_change (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    membership_id uuid not null,
    from_code     text,
    to_code       text,
    changed_at    timestamp not null default (now() at time zone 'utc'),
    by_account_id uuid default app_setting_uuid('app.account_id'),  -- null = calcolo automatico
    reason        text not null,
    ref           text,
    primary key (tenant_id, id),
    foreign key (tenant_id, membership_id) references membership (tenant_id, id) on delete cascade
);
create index membership_status_change_tenant_id_membership_id_changed_at_idx on membership_status_change (tenant_id, membership_id, changed_at desc);

create table membership_application (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    legal_entity_id         uuid not null,
    person_id               uuid not null,
    submitted_at            timestamp not null default (now() at time zone 'utc'),
    submitted_by_account_id uuid,
    status                  text not null default 'pending' check (status in ('pending', 'approved', 'rejected', 'withdrawn')),
    decided_on              date,
    decision_ref            text,  -- riferimento alla delibera del consiglio direttivo
    rejection_reason        text,
    membership_type_id      uuid,
    category                text,
    check ((status in ('approved', 'rejected')) = (decided_on is not null)),
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, submitted_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, membership_type_id) references membership_type (tenant_id, id)
);
alter table membership add constraint membership_tenant_id_application_id_fkey foreign key (tenant_id, application_id) references membership_application (tenant_id, id);

create table membership_fee_rate (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    fiscal_year     smallint not null,
    category        text not null,
    amount_cents    bigint not null check (amount_cents >= 0),
    primary key (tenant_id, id),
    constraint membership_fee_rate_tenant_id_legal_entity_id_fiscal_year_c_key unique (tenant_id, legal_entity_id, fiscal_year, category),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);

create table card (
    tenant_id           uuid not null default app_tenant() references platform.tenant (id),
    id                  uuid not null default uuidv7(),
    person_id           uuid not null,
    affiliation_body_id uuid not null,
    section_id          uuid,
    season_id           uuid,
    card_number         text,
    card_type           text,
    valid_from          date not null,
    valid_to            date not null,
    insurance           text,
    check (valid_to >= valid_from),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, affiliation_body_id) references affiliation_body (tenant_id, id),
    foreign key (tenant_id, section_id) references section (tenant_id, id),
    foreign key (tenant_id, season_id) references season (tenant_id, id)
);

create table offer_type (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    code                    text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n               jsonb not null check (i18n_ok(name_i18n)),
    delivery                text not null check (delivery in ('group', 'individual', 'shifts', 'membership')),
    -- [ { code, label, counts_as_present, counts_as_absence } ]
    attendance_states       jsonb check (jsonb_typeof(attendance_states) = 'array'),
    -- [ { code, label, counts_as_held, generates_recovery, counts_as_absence } ]
    occurrence_states       jsonb check (jsonb_typeof(occurrence_states) = 'array'),
    active                  boolean not null default true,
    guardian_signature_rule text check (guardian_signature_rule in ('one', 'one_with_declaration', 'both')),
    dunning_policy          jsonb,
    suspension_policy       jsonb,
    deduction_rule_code     text references platform.tax_rule (code),
    -- sovrascrivibile dall'offerta. `mode` none | pro_rata_time (con `unit` day o month);
    -- `retention` { amount_cents | percent } facoltativa. Le voci non rimborsabili restano escluse.
    refund_policy           jsonb,
    occurrence_policy       jsonb check (jsonb_typeof(occurrence_policy) = 'object'),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table offer (
    tenant_id               uuid not null default app_tenant() constraint activity_tenant_id_fkey references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    section_id              uuid not null,
    season_id               uuid,
    name_i18n               jsonb not null constraint activity_name_i18n_check check (i18n_ok(name_i18n)),
    description_i18n        jsonb constraint activity_description_i18n_check check ((description_i18n is null) or i18n_ok(description_i18n)),
    capacity                integer constraint activity_capacity_check check (capacity > 0),
    waitlist_enabled        boolean not null default true,
    requires_approval       boolean not null default false,
    starts_on               date,
    ends_on                 date,
    status                  text not null default 'draft' constraint activity_status_check check (status in ('draft', 'published', 'closed', 'archived')),
    code                    text check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    offer_type_id           uuid,
    -- [ { from, to, condition } ]: a chi vale ogni finestra (grammatica delle condizioni)
    enrollment_windows      jsonb not null default '[]'::jsonb check (jsonb_typeof(enrollment_windows) = 'array'),
    waitlist_offer_hours    integer check (waitlist_offer_hours > 0),
    custom                  jsonb not null default '{}'::jsonb,
    deleted_at              timestamp,
    guardian_signature_rule text check (guardian_signature_rule in ('one', 'one_with_declaration', 'both')),
    dunning_policy          jsonb,
    suspension_policy       jsonb,
    refund_policy           jsonb,
    occurrence_policy       jsonb check (jsonb_typeof(occurrence_policy) = 'object'),
    pass_rule               jsonb check (jsonb_typeof(pass_rule) = 'object'),
    -- Kit dell'iscrizione: le categorie di beni (lo strumento, la giacca della divisa) che ogni iscritto
    -- dell'offerta riceve; l'offerta mostra chi non ha ancora una consegna aperta per ognuna.
    loan_kit                jsonb not null default '[]'::jsonb,
    constraint activity_check1 check (ends_on >= starts_on),
    constraint activity_pkey primary key (tenant_id, id),
    constraint activity_tenant_id_section_id_fkey foreign key (tenant_id, section_id) references section (tenant_id, id),
    constraint activity_tenant_id_season_id_fkey foreign key (tenant_id, season_id) references season (tenant_id, id),
    constraint offer_code_unique unique (tenant_id, code),
    foreign key (tenant_id, offer_type_id) references offer_type (tenant_id, id)
);
alter table role_assignment add constraint role_assignment_tenant_id_activity_id_fkey foreign key (tenant_id, offer_id) references offer (tenant_id, id);

create table offer_schedule (
    tenant_id       uuid not null default app_tenant() constraint activity_schedule_tenant_id_fkey references platform.tenant (id),
    id              uuid not null default uuidv7(),
    offer_id        uuid not null,
    dtstart         timestamp not null,  -- ora locale Europe/Rome
    duration_minutes integer not null constraint activity_schedule_duration_check check (duration_minutes > 0),
    rrule           text,
    exdates         jsonb not null default '[]'::jsonb check (jsonb_typeof(exdates) = 'array'),
    location        text,
    space_id        uuid,
    staff_person_id uuid,
    constraint activity_schedule_pkey primary key (tenant_id, id),
    constraint activity_schedule_tenant_id_activity_id_fkey foreign key (tenant_id, offer_id) references offer (tenant_id, id) on delete cascade,
    foreign key (tenant_id, staff_person_id) references person (tenant_id, id)
);

create table offer_staff (
    tenant_id uuid not null default app_tenant() constraint activity_staff_tenant_id_fkey references platform.tenant (id),
    offer_id  uuid not null,
    person_id uuid not null,
    role      text not null constraint activity_staff_role_check check (role in ('head_coach', 'coach', 'assistant', 'manager', 'companion')),
    constraint activity_staff_pkey primary key (tenant_id, offer_id, person_id, role),
    constraint activity_staff_tenant_id_activity_id_fkey foreign key (tenant_id, offer_id) references offer (tenant_id, id) on delete cascade,
    constraint activity_staff_tenant_id_person_id_fkey foreign key (tenant_id, person_id) references person (tenant_id, id)
);

create table offer_teacher (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    offer_id   uuid not null,
    person_id  uuid not null,
    created_at timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, offer_id, person_id),
    foreign key (tenant_id, offer_id) references offer (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);

create table offer_price (
    tenant_id                   uuid not null default app_tenant() constraint activity_price_tenant_id_fkey references platform.tenant (id),
    id                          uuid not null default uuidv7(),
    offer_id                    uuid not null,
    kind                        text,
    label_i18n                  jsonb not null constraint activity_price_label_i18n_check check (i18n_ok(label_i18n)),
    amount_cents                bigint not null constraint activity_price_amount_cents_check check (amount_cents >= 0),
    installment_plan_id         uuid,
    mandatory                   boolean not null default true,
    -- voce di listino: codice, voce d'entrata o natura, sconti, rimborso, prezzo libero, categoria
    code                        text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    revenue_category_id         uuid,
    revenue_nature_code         text references platform.revenue_nature (code),
    discountable                boolean not null default true,
    refundable                  boolean not null default true,
    -- conta nella detrazione del tipo di offerta: il corso sì, la quota associativa o l'assicurazione no
    deductible                  boolean not null default false,
    pay_what_you_want_min_cents bigint check (pay_what_you_want_min_cents >= 0),
    participant_category        text,
    sort                        smallint not null default 0,
    section_split               jsonb check (jsonb_typeof(section_split) = 'array'),
    membership_type_id          uuid,
    membership_category         text,
    constraint activity_price_pkey primary key (tenant_id, id),
    constraint activity_price_tenant_id_activity_id_fkey foreign key (tenant_id, offer_id) references offer (tenant_id, id) on delete cascade,
    constraint offer_price_code unique (tenant_id, offer_id, code),
    constraint offer_price_revenue check ((revenue_category_id is null) <> (revenue_nature_code is null)),
    foreign key (tenant_id, membership_type_id) references membership_type (tenant_id, id)
);

create table offer_option (
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    offer_id                uuid not null,
    code                    text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    label_i18n              jsonb not null check (i18n_ok(label_i18n)),
    min_choices             smallint not null default 1 check (min_choices >= 0),
    max_choices             smallint not null default 1,
    per_choice_of_option_id uuid,  -- opzione ripetuta per ogni scelta di un'altra (un laboratorio per ogni settimana)
    sort                    integer not null default 0,
    -- Regole comuni delle opzioni, senza scrivere codice: la stessa scelta (per etichetta) una volta
    -- sola fra le scelte madri (lo stesso laboratorio in una settimana sola), e un minimo di scelte
    -- madri consecutive per una scelta (danza: almeno due settimane di fila).
    no_repeat               boolean not null default false,
    check ((max_choices >= min_choices) and (max_choices > 0)),
    primary key (tenant_id, id),
    unique (tenant_id, offer_id, code),
    foreign key (tenant_id, offer_id) references offer (tenant_id, id) on delete cascade,
    foreign key (tenant_id, per_choice_of_option_id) references offer_option (tenant_id, id)
);

create table offer_option_choice (
    tenant_id        uuid not null default app_tenant() references platform.tenant (id),
    id               uuid not null default uuidv7(),
    offer_option_id  uuid not null,
    code             text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    label_i18n       jsonb not null check (i18n_ok(label_i18n)),
    price_cents      bigint not null default 0,  -- supplemento, o riduzione se negativo (es. mezza giornata)
    capacity         integer check (capacity > 0),
    -- vale solo insieme a questa scelta dell'opzione da cui dipende (il laboratorio di una settimana)
    parent_choice_id uuid,
    sort             integer not null default 0,
    min_consecutive  smallint check (min_consecutive >= 2),
    -- Formule di un corso (5/11/2026): una scelta di un'opzione dice se chi la sceglie partecipa alle
    -- lezioni collettive (es. «Solo individuale» no). Di partenza sì: nessun corso cambia.
    in_group_lessons boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, offer_option_id, code),
    foreign key (tenant_id, offer_option_id) references offer_option (tenant_id, id) on delete cascade,
    foreign key (tenant_id, parent_choice_id) references offer_option_choice (tenant_id, id)
);

create table offer_addon (
    tenant_id      uuid not null default app_tenant() references platform.tenant (id),
    id             uuid not null default uuidv7(),
    offer_id       uuid not null,
    addon_offer_id uuid not null,
    check (offer_id <> addon_offer_id),
    primary key (tenant_id, id),
    unique (tenant_id, offer_id, addon_offer_id),
    foreign key (tenant_id, offer_id) references offer (tenant_id, id),
    foreign key (tenant_id, addon_offer_id) references offer (tenant_id, id)
);
create index offer_addon_tenant_id_addon_offer_id_idx on offer_addon (tenant_id, addon_offer_id);

create table requirement_rule (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    offer_type_id uuid,
    offer_id      uuid,
    code          text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n     jsonb not null check (i18n_ok(name_i18n)),
    category      text,  -- categoria di partecipante a cui si applica; vuota = tutte
    condition     jsonb not null,
    severity      text not null default 'warn' check (severity in ('info', 'warn', 'approval', 'waitlist', 'block')),
    sort          integer not null default 0,
    -- Regole d'iscrizione scritte: un'espressione (MiniJinja isolata, come le formule di prezzo) al
    -- posto della condizione, vera quando la regola è rispettata; vede persona e scelte dell'iscrizione.
    script        text check (length(script) <= 2000),
    check (num_nonnulls(offer_type_id, offer_id) = 1),
    primary key (tenant_id, id),
    unique nulls not distinct (tenant_id, offer_type_id, offer_id, code),
    foreign key (tenant_id, offer_type_id) references offer_type (tenant_id, id) on delete cascade,
    foreign key (tenant_id, offer_id) references offer (tenant_id, id) on delete cascade
);

create table enrollment (
    tenant_id                      uuid not null default app_tenant() references platform.tenant (id),
    id                             uuid not null default uuidv7(),
    offer_id                       uuid not null,
    person_id                      uuid not null,
    status                         text not null default 'pending_payment' check (status in ('pending_payment', 'pending_approval', 'pending_signature', 'waitlisted', 'place_offered', 'active', 'trial', 'suspended', 'withdrawn', 'transferred', 'rejected')),
    channel                        text not null default 'online' check (channel in ('online', 'desk', 'import')),
    enrolled_by_account_id         uuid,
    created_at                     timestamp not null default (now() at time zone 'utc'),
    waitlisted_at                  timestamp,
    activated_at                   timestamp,
    withdrawn_at                   timestamp,
    withdrawal_reason              text,
    participant_category           text,
    custom                         jsonb not null default '{}'::jsonb,
    ended_on                       date,
    place_offered_until            timestamp,
    parent_enrollment_id           uuid,
    transferred_from_enrollment_id uuid,
    -- la condizione su `enrollment.promo_code`.
    promo_code                     text check ((promo_code is null) or (promo_code ~ '^[A-Z0-9_-]{1,40}$')),
    primary key (tenant_id, id),
    constraint enrollment_tenant_id_activity_id_fkey foreign key (tenant_id, offer_id) references offer (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, enrolled_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, parent_enrollment_id) references enrollment (tenant_id, id),
    foreign key (tenant_id, transferred_from_enrollment_id) references enrollment (tenant_id, id)
);
create index enrollment_person on enrollment (tenant_id, person_id);
create unique index enrollment_alive on enrollment (tenant_id, offer_id, person_id) where (status not in ('withdrawn', 'transferred', 'rejected'));
create index enrollment_tenant_id_offer_id_status_waitlisted_at_idx on enrollment (tenant_id, offer_id, status, waitlisted_at);
create index enrollment_tenant_id_place_offered_until_idx on enrollment (tenant_id, place_offered_until) where (status = 'place_offered');
create index enrollment_tenant_id_parent_enrollment_id_idx on enrollment (tenant_id, parent_enrollment_id) where (parent_enrollment_id is not null);
alter table document_request add constraint document_request_tenant_id_enrollment_id_fkey foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id);

create table enrollment_option (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    enrollment_id          uuid not null,
    offer_option_choice_id uuid not null,
    quantity               smallint not null default 1 check (quantity > 0),
    removed_at             timestamp,
    primary key (tenant_id, enrollment_id, offer_option_choice_id),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id) on delete cascade,
    foreign key (tenant_id, offer_option_choice_id) references offer_option_choice (tenant_id, id)
);

create table enrollment_suspension (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    enrollment_id         uuid not null,
    starts_on             date not null,
    ends_on               date,
    reason                text not null check (reason <> ''),
    effect                text not null check (effect in ('shift', 'due', 'reduce')),
    previous_status       text not null,  -- lo stato a cui torna l'iscrizione alla ripresa
    resumed_at            timestamp,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid default app_setting_uuid('app.account_id'),
    check ((ends_on is null) or (ends_on >= starts_on)),
    primary key (tenant_id, id),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id)
);
create index enrollment_suspension_tenant_id_enrollment_id_idx on enrollment_suspension (tenant_id, enrollment_id);

create table price_rule (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    code       text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n  jsonb not null check (i18n_ok(name_i18n)),
    condition  jsonb not null default '{"all": []}'::jsonb,
    effect     jsonb not null,
    -- false: sconto non cumulabile, vince solo se conviene più della somma degli altri
    combinable boolean not null default true,
    priority   integer not null default 0,
    valid_from date,
    valid_to   date,
    active     boolean not null default true,
    check ((valid_to is null) or (valid_from is null) or (valid_to >= valid_from)),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

-- Tariffari (7/11/2026): più tariffe a scelta per chi prenota uno spazio, come i biglietti di un
-- museo («2 interi, 1 ridotto»). Ogni tariffa ha il prezzo a persona e una condizione facoltativa
-- su chi prenota (socio, gruppo, età, iscrizioni). Uno spazio col tariffario lo usa al posto delle
-- sue tariffe automatiche.
create table price_list (
    tenant_id           uuid not null default app_tenant() references platform.tenant (id),
    id                  uuid not null default uuidv7(),
    code                text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name                text not null check (length(trim(both from name)) > 0),
    revenue_nature_code text not null default 'specific_consideration' references platform.revenue_nature (code),
    created_at          timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, code)
);

create table price_list_item (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    id            uuid not null default uuidv7(),
    price_list_id uuid not null,
    code          text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    label         text not null check (length(trim(both from label)) > 0),
    amount_cents  bigint not null check (amount_cents >= 0),
    condition     jsonb,  -- sui fatti di chi prenota (grammatica delle condizioni); null = per tutti
    sort          smallint not null default 0,
    -- Posti per tariffa e un codice per persona (7/11/2026). Una tariffa del tariffario può avere i
    -- suoi posti per turno (20 VIP oltre ai posti dello spazio). Uno spazio può dare un codice a ogni
    -- persona della prenotazione: all'ingresso ognuno passa col suo, e il codice della prenotazione
    -- fa passare chi non è ancora entrato.
    capacity      integer check (capacity > 0),
    primary key (tenant_id, id),
    unique (tenant_id, price_list_id, code),
    foreign key (tenant_id, price_list_id) references price_list (tenant_id, id) on delete cascade
);
