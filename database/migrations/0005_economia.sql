-- 0005_economia.sql — Addebiti, rate, pagamenti, rimborsi, documenti fiscali, credito, banca, cassa, prima nota, preventivi.
--
-- Schema compatto (7/11/2026): sostituisce le migrazioni 0001–0179 (nella storia di git), generato
-- dal database che le aveva applicate tutte e verificato con pg_dump: uguale, salvo i nomi
-- predefiniti dei not null e due controlli dei codici (legal_entity, section) ora validi.

create table revenue_category (
    tenant_id           uuid not null default app_tenant() references platform.tenant (id),
    id                  uuid not null default uuidv7(),
    code                text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    name_i18n           jsonb not null check (i18n_ok(name_i18n)),
    revenue_nature_code text not null references platform.revenue_nature (code),
    active              boolean not null default true,
    primary key (tenant_id, id),
    unique (tenant_id, code)
);
alter table offer_price add constraint offer_price_tenant_id_revenue_category_id_fkey foreign key (tenant_id, revenue_category_id) references revenue_category (tenant_id, id);

-- addebito
create table charge (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),  -- addebito
    id                     uuid not null default uuidv7(),
    legal_entity_id        uuid not null,
    section_id             uuid,  -- centro di costo; null = ente
    person_id              uuid not null,  -- a chi si riferisce (atleta, socio)
    enrollment_id          uuid,
    kind                   text,
    description            text not null,  -- in italiano: finisce sulle ricevute
    season_id              uuid,
    fiscal_year            smallint,
    list_amount_cents      bigint not null check (list_amount_cents >= 0),
    created_at             timestamp not null default (now() at time zone 'utc'),
    created_by_account_id  uuid,
    cancelled_at           timestamp,
    cancel_reason          text,
    revenue_category_id    uuid,  -- l'addebito porta la voce d'entrata (o la natura) e la voce di listino da cui nasce
    revenue_nature_code    text references platform.revenue_nature (code),
    offer_price_id         uuid,
    -- l'addebito nasce da un'iscrizione, una prenotazione, un prestito, una pratica o a mano
    source                 text not null default 'manual' check (source in ('enrollment', 'booking', 'loan', 'practice', 'manual', 'late_fee', 'import', 'ticket')),
    applied_rules          jsonb not null default '[]'::jsonb,
    offer_option_choice_id uuid,  -- ricorda la scelta da cui viene, così togliere la scelta annulla il suo addebito.
    section_split          jsonb check (jsonb_typeof(section_split) = 'array'),
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, section_id) references section (tenant_id, id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id),
    foreign key (tenant_id, season_id) references season (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, revenue_category_id) references revenue_category (tenant_id, id),
    foreign key (tenant_id, offer_price_id) references offer_price (tenant_id, id),
    foreign key (tenant_id, offer_option_choice_id) references offer_option_choice (tenant_id, id)
);
create index charge_person on charge (tenant_id, person_id);
alter table membership_period add constraint membership_period_tenant_id_charge_id_fkey foreign key (tenant_id, charge_id) references charge (tenant_id, id);

-- sconto, maggiorazione, abbuono: righe esplicite, mai modifiche
create table charge_adjustment (
    -- sconto, maggiorazione, abbuono: righe esplicite, mai modifiche
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    charge_id             uuid not null,
    kind                  text not null check (kind in ('discount', 'surcharge', 'write_off', 'withdrawal', 'modification', 'transfer', 'suspension', 'late_fee', 'cancellation')),
    amount_cents          bigint not null check (amount_cents <> 0),  -- negativo = riduzione
    reason                text not null,
    created_at            timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, charge_id) references charge (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create table installment_plan (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    id        uuid not null default uuidv7(),
    name_i18n jsonb not null check (i18n_ok(name_i18n)),
    code      text not null check (code ~ '^[a-z0-9][a-z0-9_-]*$'),
    primary key (tenant_id, id),
    constraint installment_plan_code unique (tenant_id, code)
);
alter table offer_price add constraint activity_price_tenant_id_installment_plan_id_fkey foreign key (tenant_id, installment_plan_id) references installment_plan (tenant_id, id);

create table installment_plan_line (
    tenant_id        uuid not null default app_tenant() references platform.tenant (id),
    plan_id          uuid not null,
    seq              smallint not null check (seq > 0),
    due_date         date,
    -- quota in punti base; somma 10000
    share_bp         integer not null check ((share_bp >= 1) and (share_bp <= 10000)),
    due_rule         jsonb not null,
    min_amount_cents bigint check (min_amount_cents >= 0),
    primary key (tenant_id, plan_id, seq),
    foreign key (tenant_id, plan_id) references installment_plan (tenant_id, id) on delete cascade
);

-- rata
create table installment (
    tenant_id                   uuid not null default app_tenant() references platform.tenant (id),  -- rata
    id                          uuid not null default uuidv7(),
    charge_id                   uuid not null,
    seq                         smallint not null check (seq > 0),
    due_date                    date not null,
    amount_cents                bigint not null check (amount_cents > 0),
    cancelled_at                timestamp,
    cancel_reason               text,
    -- con una rata in più dovuta subito; la rata ricorda di quale rata è la mora, così non riceve
    -- promemoria né altra mora.
    late_fee_for_installment_id uuid,
    primary key (tenant_id, id),
    unique (tenant_id, charge_id, seq),
    foreign key (tenant_id, charge_id) references charge (tenant_id, id),
    foreign key (tenant_id, late_fee_for_installment_id) references installment (tenant_id, id)
);
create index installment_due on installment (tenant_id, due_date);

-- incasso reale
create table payment (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),  -- incasso reale
    id                     uuid not null default uuidv7(),
    legal_entity_id        uuid not null,
    payer_person_id        uuid,  -- chi paga: serve sulla ricevuta per la detrazione
    method                 text not null check (method in ('card', 'sepa_debit', 'bank_transfer', 'cash', 'pos', 'check', 'voucher', 'credit', 'other')),
    amount_cents           bigint not null check (amount_cents > 0),
    fee_cents              bigint not null default 0 check (fee_cents >= 0),
    status                 text not null default 'pending' check (status in ('pending', 'succeeded', 'failed', 'cancelled')),
    received_on            date,
    provider               text check (provider in ('stripe', 'fake')),
    provider_ref           text,
    recorded_by_account_id uuid,
    note                   text,
    created_at             timestamp not null default (now() at time zone 'utc'),
    cash_closing_id        uuid,
    void_reason            text,  -- passa ad annullato con motivo, autore e data (permesso `payment.void`).
    voided_at              timestamp,
    voided_by_account_id   uuid,
    -- borse di studio): l'incasso `voucher` ha come pagante un'organizzazione, non la famiglia, e non
    -- dà ricevuta alla famiglia, così il riepilogo per il 730 conta solo quanto lei ha pagato.
    payer_organization_id  uuid,
    -- Più conti bancari per entità: l'estratto conto si importa su un conto (i doppioni si
    -- riconoscono per conto), e ogni riga diventa il movimento giusto: un incasso, una spesa, un
    -- movimento a mano o un giroconto. L'incasso nato da un bonifico ricorda il conto su cui è
    -- arrivato, così la prima nota non deve indovinarlo dal metodo.
    cash_account_id        uuid,
    check (fee_cents <= amount_cents),
    constraint payment_check1 check ((provider is null) = (provider_ref is null)),
    constraint payment_check2 check ((status <> 'succeeded') or (received_on is not null)),
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, payer_person_id) references person (tenant_id, id),
    foreign key (tenant_id, recorded_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, voided_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, payer_organization_id) references organization (tenant_id, id),
    constraint payment_voucher_payer check ((method <> 'voucher') or ((payer_organization_id is not null) and (payer_person_id is null)))
);
create unique index payment_provider_ref on payment (tenant_id, provider, provider_ref) where (provider_ref is not null);
create index payment_payer on payment (tenant_id, payer_person_id);
create index payment_tenant_id_recorded_by_account_id_idx on payment (tenant_id, recorded_by_account_id) where ((method = 'cash') and (cash_closing_id is null));

-- Un pagamento può coprire più rate (anche di più figli), una rata può essere pagata in più volte.
create table payment_allocation (
    tenant_id      uuid not null default app_tenant() references platform.tenant (id),
    payment_id     uuid not null,
    installment_id uuid not null,
    amount_cents   bigint not null check (amount_cents > 0),
    primary key (tenant_id, payment_id, installment_id),
    foreign key (tenant_id, payment_id) references payment (tenant_id, id),
    foreign key (tenant_id, installment_id) references installment (tenant_id, id)
);
create index payment_allocation_installment on payment_allocation (tenant_id, installment_id);

create table refund (
    tenant_id              uuid not null default app_tenant() references platform.tenant (id),
    id                     uuid not null default uuidv7(),
    payment_id             uuid not null,
    amount_cents           bigint not null check (amount_cents > 0),
    refunded_on            date not null,
    provider_ref           text,
    reason                 text not null,
    created_by_account_id  uuid,
    created_at             timestamp not null default (now() at time zone 'utc'),
    method                 text not null default 'bank_transfer' check (method in ('provider', 'bank_transfer', 'cash', 'credit')),
    approved_by_account_id uuid,
    -- un rimborso in contanti esce dalla cassa di chi lo fa: entra nella sua chiusura, una volta
    cash_closing_id        uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, payment_id) references payment (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id),
    foreign key (tenant_id, approved_by_account_id) references account (tenant_id, id)
);

create table document_counter (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    legal_entity_id uuid not null,
    kind            text not null,
    series          text not null default '',
    year            smallint not null,
    last_number     integer not null,
    primary key (tenant_id, legal_entity_id, kind, series, year),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);

create table fiscal_document (
    tenant_id            uuid not null default app_tenant() references platform.tenant (id),
    id                   uuid not null default uuidv7(),
    legal_entity_id      uuid not null,
    kind                 text not null check (kind in ('receipt', 'donation_receipt', 'invoice', 'credit_note')),
    series               text not null default '',
    year                 smallint not null,
    number               integer not null check (number > 0),
    issued_on            date not null,
    payment_id           uuid,
    related_document_id  uuid,  -- nota di credito → documento stornato; ricevuta riemessa → quella che sostituisce
    issuer               jsonb not null,  -- copie dei dati al momento dell'emissione: l'anagrafica può cambiare dopo
    recipient            jsonb not null,  -- chi paga
    beneficiary          jsonb,  -- ragazzo 5–18 anni, per le detrazioni sport e musica (art. 15 TUIR)
    lines                jsonb not null,
    total_cents          bigint not null,
    pdf_key              text,
    created_at           timestamp not null default (now() at time zone 'utc'),
    document_template_id uuid,
    data                 jsonb,
    verification_code    text,
    check (extract(year from issued_on) = (year)::numeric),
    primary key (tenant_id, id),
    constraint fiscal_document_tenant_id_legal_entity_id_kind_series_year__key unique (tenant_id, legal_entity_id, kind, series, year, number),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, payment_id) references payment (tenant_id, id),
    foreign key (tenant_id, related_document_id) references fiscal_document (tenant_id, id),
    foreign key (tenant_id, document_template_id) references document_template (tenant_id, id),
    constraint fiscal_document_verification unique (tenant_id, verification_code)
);
-- una ricevuta per incasso; la riemissione (stornata la precedente) punta a quella che sostituisce
create unique index fiscal_document_receipt on fiscal_document (tenant_id, payment_id) where (kind = 'receipt' and related_document_id is null);
create unique index fiscal_document_reissue on fiscal_document (tenant_id, related_document_id) where (kind = 'receipt');

create table dunning_log (
    tenant_id      uuid not null default app_tenant() references platform.tenant (id),
    id             uuid not null default uuidv7(),
    installment_id uuid not null,
    kind           text not null check (kind in ('reminder', 'notice', 'escalation', 'late_fee')),
    days           integer not null,
    sent_at        timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    unique (tenant_id, installment_id, kind, days),
    foreign key (tenant_id, installment_id) references installment (tenant_id, id)
);

create table prepaid_account (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    person_id       uuid not null,
    legal_entity_id uuid not null,
    -- `family`: vale anche per gli addebiti dei minori di cui è tutore
    scope           text not null default 'family' check (scope in ('person', 'family')),
    primary key (tenant_id, id),
    unique (tenant_id, person_id, legal_entity_id),
    foreign key (tenant_id, person_id) references person (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);

-- solo inserimenti: il saldo è la somma
create table prepaid_entry (
    -- solo inserimenti: il saldo è la somma
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    prepaid_account_id    uuid not null,
    amount_cents          bigint not null check (amount_cents <> 0),
    origin                text not null check (origin in ('prepaid', 'refund', 'transfer', 'modification', 'manual', 'import', 'use', 'expiry')),
    payment_id            uuid,
    refund_id             uuid,
    note                  text,
    at                    timestamp not null default (now() at time zone 'utc'),
    created_by_account_id uuid default app_setting_uuid('app.account_id'),
    expires_on            date,
    primary key (tenant_id, id),
    foreign key (tenant_id, prepaid_account_id) references prepaid_account (tenant_id, id),
    foreign key (tenant_id, payment_id) references payment (tenant_id, id),
    foreign key (tenant_id, refund_id) references refund (tenant_id, id)
);
create index prepaid_entry_tenant_id_prepaid_account_id_idx on prepaid_entry (tenant_id, prepaid_account_id);

create table bank_transaction (
    tenant_id        uuid not null default app_tenant() references platform.tenant (id),
    id               uuid not null default uuidv7(),
    legal_entity_id  uuid not null,
    booked_on        date not null,
    amount_cents     bigint not null check (amount_cents <> 0),
    description      text not null default '',
    counterparty     text,
    fingerprint      text not null,
    payment_id       uuid,
    matched_at       timestamp,
    imported_at      timestamp not null default (now() at time zone 'utc'),
    cash_account_id  uuid not null,
    expense_id       uuid,
    cash_entry_id    uuid,
    cash_transfer_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, payment_id) references payment (tenant_id, id),
    check (num_nonnulls(payment_id, expense_id, cash_entry_id, cash_transfer_id) <= 1),
    unique (tenant_id, cash_account_id, fingerprint)
);
create unique index bank_transaction_payment on bank_transaction (tenant_id, payment_id) where (payment_id is not null);

create table cash_closing (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    account_id      uuid not null,
    expected_cents  bigint not null,
    counted_cents   bigint not null check (counted_cents >= 0),
    payments        integer not null,
    note            text,
    closed_at       timestamp not null default (now() at time zone 'utc'),
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, account_id) references account (tenant_id, id)
);
alter table payment add constraint payment_tenant_id_cash_closing_id_fkey foreign key (tenant_id, cash_closing_id) references cash_closing (tenant_id, id);
alter table refund add constraint refund_tenant_id_cash_closing_id_fkey foreign key (tenant_id, cash_closing_id) references cash_closing (tenant_id, id);

create table cash_account (
    tenant_id       uuid not null default app_tenant() references platform.tenant (id),
    id              uuid not null default uuidv7(),
    legal_entity_id uuid not null,
    kind            text not null check (kind in ('cash', 'bank')),
    name            text not null check (length(trim(both from name)) > 0),
    -- metodi di incasso e rimborso che entrano o escono da qui (`cash`, `bank_transfer`, `card`…)
    methods         jsonb not null default '[]'::jsonb check (jsonb_typeof(methods) = 'array'),
    active          boolean not null default true,
    primary key (tenant_id, id),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id)
);
alter table payment add constraint payment_tenant_id_cash_account_id_fkey foreign key (tenant_id, cash_account_id) references cash_account (tenant_id, id);
alter table bank_transaction add constraint bank_transaction_tenant_id_cash_account_id_fkey foreign key (tenant_id, cash_account_id) references cash_account (tenant_id, id);

create table cash_account_opening (
    tenant_id         uuid not null default app_tenant() references platform.tenant (id),
    cash_account_id   uuid not null,
    opening_on        date not null,  -- saldo all'inizio di questo giorno, di solito il primo dell'esercizio
    opening_cents     bigint not null,
    set_by_account_id uuid,
    primary key (tenant_id, cash_account_id, opening_on),
    foreign key (tenant_id, cash_account_id) references cash_account (tenant_id, id) on delete cascade,
    foreign key (tenant_id, set_by_account_id) references account (tenant_id, id)
);

-- movimenti inseriti a mano (interessi, spese bancarie, entrate senza ricevuta…)
create table cash_entry (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    cash_account_id       uuid not null,
    entry_date            date not null,
    amount_cents          bigint not null check (amount_cents <> 0),  -- positivo entrata, negativo uscita
    description           text not null check (length(trim(both from description)) > 0),
    created_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, cash_account_id) references cash_account (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);
alter table bank_transaction add constraint bank_transaction_tenant_id_cash_entry_id_fkey foreign key (tenant_id, cash_entry_id) references cash_entry (tenant_id, id);

create table cash_transfer (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    from_cash_account_id  uuid not null,
    to_cash_account_id    uuid not null,
    amount_cents          bigint not null check (amount_cents > 0),
    transferred_on        date not null,
    note                  text,
    created_by_account_id uuid,
    check (from_cash_account_id <> to_cash_account_id),
    primary key (tenant_id, id),
    foreign key (tenant_id, from_cash_account_id) references cash_account (tenant_id, id),
    foreign key (tenant_id, to_cash_account_id) references cash_account (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);
alter table bank_transaction add constraint bank_transaction_tenant_id_cash_transfer_id_fkey foreign key (tenant_id, cash_transfer_id) references cash_transfer (tenant_id, id);

create table cost_center (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    id        uuid not null default uuidv7(),
    -- `section`, `event`, `project`, `fundraising`
    kind      text not null check (kind in ('section', 'event', 'project', 'fundraising')),
    name      text not null check (length(trim(both from name)) > 0),
    closed_on date,
    primary key (tenant_id, id)
);

create table cost_center_link (
    tenant_id      uuid not null default app_tenant() references platform.tenant (id),
    source         text not null,
    source_id      uuid not null,
    cost_center_id uuid not null,
    primary key (tenant_id, source, source_id),
    foreign key (tenant_id, cost_center_id) references cost_center (tenant_id, id)
);

create table expense (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    cash_account_id       uuid not null,
    organization_id       uuid,
    supplier              text,
    description           text not null check (length(trim(both from description)) > 0),
    amount_cents          bigint not null check (amount_cents > 0),
    paid_on               date not null,
    created_by_account_id uuid,
    primary key (tenant_id, id),
    foreign key (tenant_id, cash_account_id) references cash_account (tenant_id, id),
    foreign key (tenant_id, organization_id) references organization (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);
alter table bank_transaction add constraint bank_transaction_tenant_id_expense_id_fkey foreign key (tenant_id, expense_id) references expense (tenant_id, id);

-- il giustificativo (fattura, scontrino), fuori dall'audit per non copiarne i byte
create table expense_attachment (
    tenant_id    uuid not null default app_tenant() references platform.tenant (id),
    expense_id   uuid not null,
    file_name    text not null,
    content_type text not null,
    path         text not null,  -- file cifrato sul disco di Laravel (files.rs)
    primary key (tenant_id, expense_id),
    foreign key (tenant_id, expense_id) references expense (tenant_id, id) on delete cascade
);

create table tag (
    tenant_id   uuid not null default app_tenant() references platform.tenant (id),
    id          uuid not null default uuidv7(),
    name        text not null check (length(trim(both from name)) > 0),
    color       text,
    report_line text,  -- voce del rendiconto per cassa (modello D degli ETS) proposta nell'esportazione [S]
    archived_at timestamp,
    primary key (tenant_id, id)
);
create unique index tag_name on tag (tenant_id, lower(name)) where (archived_at is null);

-- tag e centro di costo di un movimento: `source` è l'origine (`payment`, `payment_fee`, `refund`,
-- `payout_batch`, `expense`, `cash_entry`, `cash_transfer`) e `source_id` la sua riga
create table tag_link (
    tenant_id uuid not null default app_tenant() references platform.tenant (id),
    tag_id    uuid not null,
    source    text not null,
    source_id uuid not null,
    primary key (tenant_id, tag_id, source, source_id),
    foreign key (tenant_id, tag_id) references tag (tenant_id, id) on delete cascade
);
create index tag_link_source on tag_link (tenant_id, source, source_id);

-- Fatture e preventivi tornano (4/11/2026): l'utente voleva togliere solo l'invio allo SdI.
-- La tabella è quella di 0118; i preventivi tolti da 0139 erano solo dati di prova.
create table estimate (
    tenant_id             uuid not null default app_tenant() references platform.tenant (id),
    id                    uuid not null default uuidv7(),
    legal_entity_id       uuid not null,
    organization_id       uuid not null,
    year                  smallint not null,
    number                integer not null check (number > 0),
    issued_on             date not null,
    valid_until           date,
    lines                 jsonb not null,
    notes                 text check (length(notes) <= 2000),
    total_cents           bigint not null,
    status                text not null default 'open' check (status in ('open', 'accepted', 'rejected', 'invoiced')),
    invoice_id            uuid,
    created_by_account_id uuid,
    created_at            timestamp not null default (now() at time zone 'utc'),
    check ((valid_until is null) or (valid_until >= issued_on)),
    constraint estimate_check1 check ((status = 'invoiced') = (invoice_id is not null)),
    primary key (tenant_id, id),
    unique (tenant_id, legal_entity_id, year, number),
    foreign key (tenant_id, legal_entity_id) references legal_entity (tenant_id, id),
    foreign key (tenant_id, organization_id) references organization (tenant_id, id),
    foreign key (tenant_id, invoice_id) references fiscal_document (tenant_id, id),
    foreign key (tenant_id, created_by_account_id) references account (tenant_id, id)
);

create function check_money_balance() returns trigger
    language plpgsql
    as $$
declare
    r record := new;
begin
    if (select coalesce(sum(amount_cents), 0) from payment_allocation
         where tenant_id = r.tenant_id and payment_id = r.payment_id)
     + (select coalesce(sum(amount_cents), 0) from refund
         where tenant_id = r.tenant_id and payment_id = r.payment_id)
     > (select amount_cents from payment where tenant_id = r.tenant_id and id = r.payment_id) then
        raise exception 'pagamento % allocato o rimborsato oltre il suo importo', r.payment_id
            using errcode = 'check_violation';
    end if;
    -- I tentativi falliti o annullati non occupano la rata: la famiglia deve poter ripagare.
    if tg_table_name = 'payment_allocation' then
        if (select coalesce(sum(pa.amount_cents), 0) from payment_allocation pa
            join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
             where pa.tenant_id = r.tenant_id and pa.installment_id = r.installment_id
               and p.status not in ('failed', 'cancelled'))
         > (select amount_cents from installment where tenant_id = r.tenant_id and id = r.installment_id) then
            raise exception 'rata % coperta oltre il suo importo', r.installment_id
                using errcode = 'check_violation';
        end if;
    end if;
    return null;
end $$;

create function next_document_number(p_legal_entity uuid, p_kind text, p_series text, p_year smallint) returns integer
    language sql
    as $$
insert into document_counter (legal_entity_id, kind, series, year, last_number)
values (p_legal_entity, p_kind, p_series, p_year, 1)
on conflict (tenant_id, legal_entity_id, kind, series, year)
    do update set last_number = document_counter.last_number + 1
returning last_number
$$;

create function fiscal_document_immutable() returns trigger
    language plpgsql
    as $$
begin
    if tg_op = 'DELETE' then
        raise exception 'documento fiscale % non cancellabile', old.id using errcode = 'integrity_constraint_violation';
    end if;
    if (to_jsonb(new) - 'pdf_key' - 'sdi_status') is distinct from (to_jsonb(old) - 'pdf_key' - 'sdi_status') then
        raise exception 'documento fiscale % non modificabile', old.id using errcode = 'integrity_constraint_violation';
    end if;
    return new;
end $$;

create function charge_revenue_locked() returns trigger
    language plpgsql
    as $$
begin
    if (new.revenue_category_id is distinct from old.revenue_category_id
        or new.revenue_nature_code is distinct from old.revenue_nature_code)
       and exists (select 1 from fiscal_document d
                   join payment_allocation pa on pa.tenant_id = d.tenant_id and pa.payment_id = d.payment_id
                   join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                   where i.tenant_id = new.tenant_id and i.charge_id = new.id) then
        raise exception 'natura dell''entrata già su una ricevuta: si cambia solo con uno storno'
            using errcode = 'check_violation';
    end if;
    return new;
end $$;

create function prepaid_entry_expiry() returns trigger
    language plpgsql
    as $$
begin
    if new.amount_cents > 0 and new.expires_on is null then
        select ((new.at at time zone 'UTC') at time zone 'Europe/Rome')::date + make_interval(months => e.credit_validity_months)
          into new.expires_on
          from prepaid_account a join legal_entity e on e.tenant_id = a.tenant_id and e.id = a.legal_entity_id
         where a.tenant_id = new.tenant_id and a.id = new.prepaid_account_id;
    end if;
    return new;
end $$;

create constraint trigger payment_allocation_balance
    after insert or update
    on payment_allocation
    deferrable initially deferred
    for each row
    execute function check_money_balance();

create constraint trigger refund_balance
    after insert or update
    on refund
    deferrable initially deferred
    for each row
    execute function check_money_balance();

create trigger fiscal_document_immutable
    before delete or update
    on fiscal_document
    for each row
    execute function fiscal_document_immutable();

create trigger revenue_locked
    before update
    on charge
    for each row
    execute function charge_revenue_locked();

create trigger expiry
    before insert
    on prepaid_entry
    for each row
    execute function prepaid_entry_expiry();

create view installment_status with (security_invoker=true) as
 select i.tenant_id,
    i.id,
    i.charge_id,
    c.person_id,
    c.section_id,
    i.seq,
    i.due_date,
    i.amount_cents,
    coalesce(sum(pa.amount_cents) filter (where p.status = 'succeeded'), 0::numeric) as paid_cents,
    i.amount_cents::numeric - coalesce(sum(pa.amount_cents) filter (where p.status = 'succeeded'), 0::numeric) as open_cents,
        case
            when coalesce(sum(pa.amount_cents) filter (where p.status = 'succeeded'), 0::numeric) >= i.amount_cents::numeric then 'paid'
            when i.due_date < (now() at time zone 'Europe/Rome')::date then 'overdue'
            else 'open'
        end as status
   from installment i
     join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id and c.cancelled_at is null
     left join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
     left join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
  group by i.tenant_id, i.id, c.person_id, c.section_id;
