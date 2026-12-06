-- 0007_attivita_e_registro.sql — Lezioni e registro, recuperi, assegnazioni, assenze e disponibilità di staff e partecipanti.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table occurrence (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    offer_id               uuid not null,
    schedule_id            uuid,
    origin                 text not null default 'schedule' check (origin in ('schedule', 'recovery', 'extra')),
    starts_at              timestamp not null,
    ends_at                timestamp not null,
    staff_person_id        uuid,
    space_id               uuid,
    state                  text,
    active                 boolean not null default true,
    recovers_occurrence_id uuid,
    -- argomento, compiti, nota per la famiglia
    content                jsonb not null default '{}'::jsonb check (jsonb_typeof(content) = 'object'),
    private_note           text,
    recorded_at            timestamp,
    recorded_by_account_id uuid,
    created_at             timestamp not null default (now() at time zone 'utc'),
    assignment_id          uuid,
    -- Lezioni fuori calendario (4/11/2026): una lezione si registra anche senza un orario dell'offerta o
    -- un'assegnazione dell'insegnante (`origin = 'extra'`). Per una lezione individuale l'occorrenza
    -- dice di quale iscrizione è, così l'elenco dei presenti è quello giusto.
    enrollment_id          uuid,
    holiday_id             uuid,
    check (ends_at > starts_at),
    primary key (tenant_id, id),
    unique (tenant_id, schedule_id, starts_at),
    constraint occurrence_tenant_id_staff_person_id_tstzrange_excl exclude using gist (tenant_id with =, staff_person_id with =, tsrange(starts_at, ends_at) with &&) where (((staff_person_id is not null) and active)),
    foreign key (tenant_id, offer_id) references offer (tenant_id, id),
    foreign key (tenant_id, schedule_id) references offer_schedule (tenant_id, id) on delete set null (schedule_id),
    foreign key (tenant_id, staff_person_id) references person (tenant_id, id),
    foreign key (tenant_id, space_id) references space (tenant_id, id),
    foreign key (tenant_id, recovers_occurrence_id) references occurrence (tenant_id, id),
    foreign key (tenant_id, recorded_by_account_id) references account (tenant_id, id),
    unique (tenant_id, assignment_id, starts_at),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id),
    foreign key (tenant_id, holiday_id) references holiday (tenant_id, id) on delete set null (holiday_id)
);
create index occurrence_tenant_id_starts_at_idx on occurrence (tenant_id, starts_at);
create index occurrence_tenant_id_offer_id_starts_at_idx on occurrence (tenant_id, offer_id, starts_at);

create table attendance (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    occurrence_id uuid not null,
    person_id     uuid not null,
    status        text not null,
    note          text,
    primary key (tenant_id, occurrence_id, person_id),
    foreign key (tenant_id, occurrence_id) references occurrence (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);

create table recovery_credit (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    enrollment_id         uuid not null,
    source_occurrence_id  uuid not null,
    reason                text not null check (reason in ('cancelled_by_staff', 'absence_with_notice', 'granted')),
    granted_by_person_id  uuid,
    expires_on            date,
    used_by_occurrence_id uuid,
    status                text not null default 'open' check (status in ('open', 'used', 'expired', 'void')),
    created_at            timestamp not null default (now() at time zone 'utc'),
    check ((status = 'used') = (used_by_occurrence_id is not null)),
    primary key (tenant_id, id),
    constraint recovery_credit_tenant_id_source_occurrence_id_enrollment_i_key unique (tenant_id, source_occurrence_id, enrollment_id),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id),
    foreign key (tenant_id, source_occurrence_id) references occurrence (tenant_id, id),
    foreign key (tenant_id, used_by_occurrence_id) references occurrence (tenant_id, id),
    foreign key (tenant_id, granted_by_person_id) references person (tenant_id, id)
);
create index recovery_credit_tenant_id_used_by_occurrence_id_idx on recovery_credit (tenant_id, used_by_occurrence_id);

create table assignment (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    enrollment_id         uuid not null,
    staff_person_id       uuid not null,
    space_id              uuid,
    dtstart               timestamp,  -- ora locale Europe/Rome
    duration_minutes      integer constraint assignment_duration_check check (duration_minutes > 0),
    rrule                 text,
    valid_from            date not null,
    valid_to              date,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    check ((valid_to is null) or (valid_to >= valid_from)),
    primary key (tenant_id, id),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id),
    foreign key (tenant_id, staff_person_id) references person (tenant_id, id),
    foreign key (tenant_id, space_id) references space (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id),
    constraint assignment_check1 check ((dtstart is null) = (duration_minutes is null))
);
create index assignment_tenant_id_enrollment_id_valid_from_idx on assignment (tenant_id, enrollment_id, valid_from);
alter table occurrence add constraint occurrence_tenant_id_assignment_id_fkey foreign key (tenant_id, assignment_id) references assignment (tenant_id, id) on delete set null (assignment_id);

create table absence_notice (
    tenant_id     uuid not null default app_tenant() references platform.tenant (id),
    occurrence_id uuid not null,
    person_id     uuid not null,
    notified_at   timestamp not null default (now() at time zone 'utc'),
    account_id    uuid,
    note          text,
    primary key (tenant_id, occurrence_id, person_id),
    foreign key (tenant_id, occurrence_id) references occurrence (tenant_id, id) on delete cascade,
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, account_id) references account (tenant_id, id)
);

