-- 0010_comunicazioni_e_dati.sql — Messaggi, notifiche, webhook, esportazioni e importazioni.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table message (
    tenant_id    uuid not null default app_tenant() references platform.tenant (id),
    id           uuid not null default uuidv7(),
    person_id    uuid,
    recipient    text not null,
    template     text not null,
    locale       text not null,
    subject      text,
    payload      jsonb not null default '{}'::jsonb,
    status       text not null default 'queued' check (status in ('queued', 'sent', 'failed', 'bounced')),
    queued_at    timestamp not null default (now() at time zone 'utc'),
    sent_at      timestamp,
    provider_ref text,
    error        text,
    channel      text not null default 'email' check (channel in ('email', 'sms', 'push', 'telegram', 'post')),
    primary key (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);
create index message_person on message (tenant_id, person_id);

-- informative e regolamenti, versionati per lingua (§14.1)
create table notice (
    -- informative e regolamenti, versionati per lingua (§14.1)
    tenant_id               uuid not null default app_tenant() references platform.tenant (id),
    id                      uuid not null default uuidv7(),
    legal_entity_id         uuid not null,
    kind                    text not null check (kind in ('privacy', 'images', 'regulation', 'marketing', 'code_of_conduct')),
    version                 text not null,
    locale                  text not null,
    title                   text not null,
    body                    text not null,
    published_at            timestamp,
    retired_at              timestamp,
    self_consent_age        smallint check ((self_consent_age >= 0) and (self_consent_age <= 18)),
    guardian_signature_rule text not null default 'one' check (guardian_signature_rule in ('one', 'one_with_declaration', 'both')),
    created_at              timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, legal_entity_id, kind, version, locale),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);
alter table consent add constraint consent_tenant_id_notice_id_fkey foreign key (tenant_id, notice_id) references notice (tenant_id, id);

-- `news` (avvisi), `digest` (riepilogo serale per la segreteria); senza riga vale il predefinito: acceso
create table notification_preference (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    person_id  uuid not null,
    category   text not null check (category = 'digest'),
    enabled    boolean not null,
    updated_at timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, person_id, category),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);

-- fin dove è arrivato il riepilogo serale delle iscrizioni
create table notification_digest (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    kind       text not null,
    sent_until timestamp not null,
    sent_on    date not null,
    primary key (tenant_id, kind)
);

-- il link di disiscrizione di un'email facoltativa: solo l'hash
create table unsubscribe_token (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    token_hash bytea primary key,
    person_id  uuid not null,
    category   text not null,
    created_at timestamp not null default (now() at time zone 'utc'),
    foreign key (tenant_id, person_id) references person (tenant_id, id)
);

create table webhook_subscription (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    name                  text not null check (length(trim(both from name)) > 0),
    event_type            text not null check (event_type in ('booking.time', 'booking.created', 'booking.updated', 'booking.cancelled', 'enrollment.created', 'enrollment.status_changed', 'payment.succeeded', 'person.created')),
    -- solo per `booking.time`: da quale orario e con quale scarto (negativo = prima)
    anchor                text check (anchor in ('start', 'end')),
    offset_minutes        integer not null default 0,
    -- uguaglianze sul contenuto dell'evento (es. {"space_id": "…"})
    filters               jsonb not null default '{}'::jsonb check (jsonb_typeof(filters) = 'object'),
    url                   text not null check (url ~ '^https?://'),
    secret                text not null,
    -- oltre questo ritardo una consegna a tempo non parte più
    max_delay_minutes     integer not null default 60 check (max_delay_minutes > 0),
    active                boolean not null default true,
    created_by_account_id uuid,
    created_at            timestamp not null default (now() at time zone 'utc'),
    check ((event_type = 'booking.time') = (anchor is not null)),
    primary key (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table webhook_delivery (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    subscription_id uuid not null,
    event_key       text not null,  -- l'evento di dominio, o la prenotazione per gli eventi a tempo
    event_type      text not null,
    scheduled_at    timestamp not null,
    status          text not null default 'pending' check (status in ('pending', 'sent', 'failed', 'cancelled', 'skipped')),
    payload         jsonb not null,
    attempts        integer not null default 0,
    response_code   integer,
    duration_ms     integer,
    error           text,
    delivered_at    timestamp,
    -- accodata come job di Laravel (webhooks::dispatch_due); torna vuota se si riprogramma
    queued_at       timestamp,
    primary key (tenant_id, id),
    unique (tenant_id, subscription_id, event_key),
    foreign key (tenant_id, subscription_id) references webhook_subscription (tenant_id, id) on delete cascade
);
create index webhook_delivery_recent on webhook_delivery (tenant_id, scheduled_at desc);
create index webhook_delivery_due on webhook_delivery (tenant_id, scheduled_at)
    where (status = 'pending' and queued_at is null);

-- Gli enti con consegne da accodare: il task che le accoda (ogni 5 secondi) passa solo da questi,
-- ognuno con la sua RLS, invece di aprire una transazione per ogni ente.
create table platform.webhook_pending (
    tenant_id uuid primary key references platform.tenant (id) on delete cascade
);

create table export_template (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    name                  text not null check (length(trim(both from name)) > 0),
    dataset               text not null check (dataset ~ '^[a-z][a-z_]*$'),  -- `members` o `enrolled`
    columns               jsonb not null check ((jsonb_typeof(columns) = 'array') and (columns <> '[]'::jsonb)),
    -- filtri dell'elenco (`section_id` per gli iscritti, `legal_entity_id` per i soci)
    filters               jsonb not null default '{}'::jsonb check (jsonb_typeof(filters) = 'object'),
    format                text not null default 'xlsx' check (format in ('xlsx', 'csv')),
    -- invio mensile: giorno del mese, destinatari e l'indirizzo dell'ente per il link
    schedule_day          smallint check ((schedule_day >= 1) and (schedule_day <= 28)),
    recipients            jsonb not null default '[]'::jsonb check (jsonb_typeof(recipients) = 'array'),
    origin                text,
    last_sent_on          date,
    created_by_account_id uuid,
    check ((schedule_day is null) or ((recipients <> '[]'::jsonb) and (origin is not null))),
    primary key (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table export_run (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    export_template_id    uuid not null,
    -- `manual` (in background) o `schedule` (invio mensile)
    trigger               text not null check (trigger in ('manual', 'schedule')),
    status                text not null default 'queued' check (status in ('queued', 'done', 'failed')),
    rows                  integer,
    file_name             text,
    content_type          text,
    path                  text,  -- file cifrato sul disco di Laravel (files.rs)
    token_hash            bytea unique,  -- link dell'email: solo l'hash, scade
    expires_at            timestamp,
    error                 text,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, export_template_id) references export_template (tenant_id, id) on delete cascade,
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table import_mapping (
    tenant_id  uuid not null default app_tenant() references platform.tenant (id),
    id         uuid not null default uuidv7(),
    kind       text not null check (kind in ('members', 'installments', 'loans')),
    name       text not null check (length(trim(both from name)) > 0),
    mapping    jsonb not null check (jsonb_typeof(mapping) = 'object'),  -- intestazione del file → campo
    created_at timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, kind, name)
);

create table import_run (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    kind                  text not null check (kind in ('members', 'installments', 'loans', 'civicrm')),
    file_name             text not null,
    path                  text not null,  -- file cifrato sul disco di Laravel (files.rs)
    status                text not null default 'ready' check (status in ('ready', 'done', 'undone')),
    mapping               jsonb,
    report                jsonb,  -- report di quadratura dell'ultima prova o dell'import
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    imported_at           timestamp,
    undone_at             timestamp,
    primary key (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table import_row (
    tenant_id    uuid not null default app_tenant() references platform.tenant (id),
    id           uuid not null default uuidv7(),
    run_id       uuid not null,
    line         integer not null,
    entity       text not null check (entity in ('person', 'membership', 'charge', 'asset_loan', 'guardianship', 'enrollment', 'cash_entry')),
    entity_id    uuid not null,
    external_ref text,
    created      boolean not null default true,
    primary key (tenant_id, id),
    foreign key (tenant_id, run_id) references import_run (tenant_id, id) on delete cascade
);
create unique index import_row_external_ref on import_row (tenant_id, entity, external_ref) where (external_ref is not null);

-- Una consegna nuova o riprogrammata: si accoderà come job di Laravel al suo orario.
create function webhook_enqueue(delivery webhook_delivery) returns void
    language sql
    as $$
    update webhook_delivery set queued_at = null
     where tenant_id = delivery.tenant_id and id = delivery.id;
    insert into platform.webhook_pending (tenant_id) values (delivery.tenant_id) on conflict do nothing;
$$;

create function webhook_on_event() returns trigger
    language plpgsql
    as $$
declare
    s webhook_subscription;
    d webhook_delivery;
begin
    for s in select * from webhook_subscription
             where tenant_id = new.tenant_id and active and event_type = new.type and new.payload @> filters loop
        insert into webhook_delivery (tenant_id, subscription_id, event_key, event_type, scheduled_at, payload)
        values (new.tenant_id, s.id, new.id::text, new.type, new.occurred_at, new.payload)
        returning * into d;
        perform webhook_enqueue(d);
    end loop;
    return null;
end $$;

create function webhook_on_booking() returns trigger
    language plpgsql
    as $$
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

create function webhook_on_enrollment() returns trigger
    language plpgsql
    as $$
begin
    if tg_op = 'INSERT' then
        insert into domain_event (tenant_id, type, subject_table, subject_id, payload)
        values (new.tenant_id, 'enrollment.created', 'enrollment', new.id,
                jsonb_build_object('id', new.id, 'person_id', new.person_id, 'offer_id', new.offer_id,
                                   'status', new.status));
    elsif new.status is distinct from old.status then
        insert into domain_event (tenant_id, type, subject_table, subject_id, payload)
        values (new.tenant_id, 'enrollment.status_changed', 'enrollment', new.id,
                jsonb_build_object('id', new.id, 'person_id', new.person_id, 'offer_id', new.offer_id,
                                   'status', new.status, 'previous_status', old.status));
    end if;
    return null;
end $$;

create function webhook_on_payment() returns trigger
    language plpgsql
    as $$
begin
    if new.status = 'succeeded' and (tg_op = 'INSERT' or old.status <> 'succeeded') then
        insert into domain_event (tenant_id, type, subject_table, subject_id, payload)
        values (new.tenant_id, 'payment.succeeded', 'payment', new.id,
                jsonb_build_object('id', new.id, 'legal_entity_id', new.legal_entity_id, 'method', new.method,
                                   'amount_cents', new.amount_cents, 'received_on', new.received_on));
    end if;
    return null;
end $$;

create trigger webhook
    after insert
    on domain_event
    for each row
    execute function webhook_on_event();

create trigger webhook
    after insert or update
    on booking
    for each row
    execute function webhook_on_booking();

create trigger webhook
    after insert or update
    on enrollment
    for each row
    execute function webhook_on_enrollment();

create trigger webhook
    after insert or update
    on payment
    for each row
    execute function webhook_on_payment();
