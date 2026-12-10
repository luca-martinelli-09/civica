//! Economia: addebiti, rate, pagamenti, rimborsi, documenti fiscali, credito, banca, cassa, prima
//! nota, preventivi.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce per
//! nome); restano SQL gli indici parziali o su espressione, le funzioni e i trigger dell'area, i
//! constraint trigger e la vista `installment_status`.
use laravel::db::schema::Blueprint;
use laravel::db::{self, AnyTransaction, Raw};

/// Adesso in UTC: il default degli istanti, `timestamp` senza fuso come in Laravel.
fn adesso() -> Raw {
    db::raw!("(now() at time zone 'utc')")
}

/// Codice stabile: minuscole, cifre, trattini.
fn codice() -> Raw {
    db::raw!("code ~ '^[a-z0-9][a-z0-9_-]*$'")
}

/// La colonna `tenant_id` di ogni tabella dell'ente: per default l'ente della transazione, che
/// deve esistere in `platform.tenant`.
fn ente(table: &mut Blueprint, tabella: &str) {
    table.uuid("tenant_id").default(db::raw!("app_tenant()"));
    table
        .foreign(["tenant_id"])
        .references("platform.tenant", ["id"])
        .name(format!("{tabella}_tenant_id_fkey"));
}

/// Chiave esterna `(tenant_id, colonna)` verso `(tenant_id, id)` di un'altra tabella dell'ente,
/// con il nome dato.
fn fk(table: &mut Blueprint, nome: &str, colonna: &str, verso: &str, a_cascata: bool) {
    let fk = table
        .foreign(["tenant_id", colonna])
        .references(verso, ["tenant_id", "id"])
        .name(nome);
    if a_cascata {
        fk.cascade_on_delete();
    }
}

/// Come `fk`, col nome di PostgreSQL `{tabella}_tenant_id_{colonna}_fkey`.
fn rif(table: &mut Blueprint, tabella: &str, colonna: &str, verso: &str, a_cascata: bool) {
    fk(table, &format!("{tabella}_tenant_id_{colonna}_fkey"), colonna, verso, a_cascata);
}

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("revenue_category", |table| {
            ente(table, "revenue_category");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.text("revenue_nature_code");
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("revenue_category_tenant_id_code_key");
            table
                .foreign(["revenue_nature_code"])
                .references("platform.revenue_nature", ["code"])
                .name("revenue_category_revenue_nature_code_fkey");
            table.check("revenue_category_code_check", codice());
            table.check("revenue_category_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
        })
        .await?;
    tx.schema()
        .alter("offer_price", |table| {
            rif(table, "offer_price", "revenue_category_id", "revenue_category", false);
        })
        .await?;

    // addebito
    tx.schema()
        .create("charge", |table| {
            ente(table, "charge");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            // centro di costo; null = ente
            table.uuid("section_id").nullable();
            // a chi si riferisce (atleta, socio): una persona o un ente socio, mai entrambi
            table.uuid("person_id").nullable();
            table.uuid("organization_id").nullable();
            table.uuid("enrollment_id").nullable();
            table.text("kind").nullable();
            // in italiano: finisce sulle ricevute
            table.text("description");
            table.uuid("season_id").nullable();
            table.small_integer("fiscal_year").nullable();
            table.big_integer("list_amount_cents");
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.timestamp("cancelled_at").nullable();
            table.text("cancel_reason").nullable();
            // l'addebito porta la voce d'entrata (o la natura) e la voce di listino da cui nasce
            table.uuid("revenue_category_id").nullable();
            table.text("revenue_nature_code").nullable();
            table.uuid("offer_price_id").nullable();
            // l'addebito nasce da un'iscrizione, una prenotazione, un prestito, una pratica o a mano
            table.text("source").default("manual");
            table.jsonb("applied_rules").default("[]");
            // ricorda la scelta da cui viene, così togliere la scelta annulla il suo addebito.
            table.uuid("offer_option_choice_id").nullable();
            table.jsonb("section_split").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "charge", "legal_entity_id", "legal_entity", false);
            rif(table, "charge", "section_id", "section", false);
            rif(table, "charge", "person_id", "person", false);
            rif(table, "charge", "organization_id", "organization", false);
            table.check(
                "charge_party_check",
                db::raw!("num_nonnulls(person_id, organization_id) = 1"),
            );
            rif(table, "charge", "enrollment_id", "enrollment", false);
            rif(table, "charge", "season_id", "season", false);
            rif(table, "charge", "created_by_account_id", "account", false);
            rif(table, "charge", "revenue_category_id", "revenue_category", false);
            rif(table, "charge", "offer_price_id", "offer_price", false);
            rif(table, "charge", "offer_option_choice_id", "offer_option_choice", false);
            table
                .foreign(["revenue_nature_code"])
                .references("platform.revenue_nature", ["code"])
                .name("charge_revenue_nature_code_fkey");
            table.check("charge_list_amount_cents_check", db::raw!("list_amount_cents >= 0"));
            table.check(
                "charge_source_check",
                db::raw!("source in ('enrollment', 'booking', 'loan', 'practice', 'manual', 'late_fee', 'import', 'ticket')"),
            );
            table.check(
                "charge_section_split_check",
                db::raw!("jsonb_typeof(section_split) = 'array'"),
            );
            table.index(["tenant_id", "person_id"]).name("charge_person");
        })
        .await?;
    // SQL: il soggetto, ricavato da persona o ente (anagrafica unica, fase 5), con la chiave verso party
    tx.query(
        "alter table charge add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table charge add constraint charge_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index charge_party_id on charge (tenant_id, party_id)")
        .statement()
        .await?;
    tx.schema()
        .alter("membership_period", |table| {
            rif(table, "membership_period", "charge_id", "charge", false);
        })
        .await?;

    // sconto, maggiorazione, abbuono: righe esplicite, mai modifiche
    tx.schema()
        .create("charge_adjustment", |table| {
            ente(table, "charge_adjustment");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("charge_id");
            table.text("kind");
            // negativo = riduzione
            table.big_integer("amount_cents");
            table.text("reason");
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "charge_adjustment", "charge_id", "charge", false);
            rif(table, "charge_adjustment", "created_by_account_id", "account", false);
            table.check(
                "charge_adjustment_kind_check",
                db::raw!("kind in ('discount', 'surcharge', 'write_off', 'withdrawal', 'modification', 'transfer', 'suspension', 'late_fee', 'cancellation')"),
            );
            table.check("charge_adjustment_amount_cents_check", db::raw!("amount_cents <> 0"));
        })
        .await?;

    tx.schema()
        .create("installment_plan", |table| {
            ente(table, "installment_plan");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.jsonb("name_i18n");
            table.text("code");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("installment_plan_code");
            table.check("installment_plan_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check("installment_plan_code_check", codice());
        })
        .await?;
    tx.schema()
        .alter("offer_price", |table| {
            fk(
                table,
                "activity_price_tenant_id_installment_plan_id_fkey",
                "installment_plan_id",
                "installment_plan",
                false,
            );
        })
        .await?;

    tx.schema()
        .create("installment_plan_line", |table| {
            ente(table, "installment_plan_line");
            table.uuid("plan_id");
            table.small_integer("seq");
            table.date("due_date").nullable();
            // quota in punti base; somma 10000
            table.integer("share_bp");
            table.jsonb("due_rule");
            table.big_integer("min_amount_cents").nullable();
            table.primary(["tenant_id", "plan_id", "seq"]);
            rif(table, "installment_plan_line", "plan_id", "installment_plan", true);
            table.check("installment_plan_line_seq_check", db::raw!("seq > 0"));
            table.check(
                "installment_plan_line_share_bp_check",
                db::raw!("(share_bp >= 1) and (share_bp <= 10000)"),
            );
            table.check(
                "installment_plan_line_min_amount_cents_check",
                db::raw!("min_amount_cents >= 0"),
            );
        })
        .await?;

    // rata
    tx.schema()
        .create("installment", |table| {
            ente(table, "installment");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("charge_id");
            table.small_integer("seq");
            table.date("due_date");
            table.big_integer("amount_cents");
            table.timestamp("cancelled_at").nullable();
            table.text("cancel_reason").nullable();
            // con una rata in più dovuta subito; la rata ricorda di quale rata è la mora, così non riceve
            // promemoria né altra mora.
            table.uuid("late_fee_for_installment_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "charge_id", "seq"])
                .name("installment_tenant_id_charge_id_seq_key");
            rif(table, "installment", "charge_id", "charge", false);
            rif(table, "installment", "late_fee_for_installment_id", "installment", false);
            table.check("installment_seq_check", db::raw!("seq > 0"));
            table.check("installment_amount_cents_check", db::raw!("amount_cents > 0"));
            table.index(["tenant_id", "due_date"]).name("installment_due");
        })
        .await?;

    // incasso reale
    tx.schema()
        .create("payment", |table| {
            ente(table, "payment");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            // chi paga: serve sulla ricevuta per la detrazione
            table.uuid("payer_person_id").nullable();
            table.text("method");
            table.big_integer("amount_cents");
            table.big_integer("fee_cents").default(0);
            table.text("status").default("pending");
            table.date("received_on").nullable();
            table.text("provider").nullable();
            table.text("provider_ref").nullable();
            table.uuid("recorded_by_account_id").nullable();
            table.text("note").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("cash_closing_id").nullable();
            // passa ad annullato con motivo, autore e data (permesso `payment.void`).
            table.text("void_reason").nullable();
            table.timestamp("voided_at").nullable();
            table.uuid("voided_by_account_id").nullable();
            // borse di studio): l'incasso `voucher` ha come pagante un'organizzazione, non la famiglia, e non
            // dà ricevuta alla famiglia, così il riepilogo per il 730 conta solo quanto lei ha pagato.
            table.uuid("payer_organization_id").nullable();
            // Più conti bancari per entità: l'estratto conto si importa su un conto (i doppioni si
            // riconoscono per conto), e ogni riga diventa il movimento giusto: un incasso, una spesa, un
            // movimento a mano o un giroconto. L'incasso nato da un bonifico ricorda il conto su cui è
            // arrivato, così la prima nota non deve indovinarlo dal metodo.
            table.uuid("cash_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "payment", "legal_entity_id", "legal_entity", false);
            rif(table, "payment", "payer_person_id", "person", false);
            rif(table, "payment", "recorded_by_account_id", "account", false);
            rif(table, "payment", "voided_by_account_id", "account", false);
            rif(table, "payment", "payer_organization_id", "organization", false);
            table.check(
                "payment_method_check",
                db::raw!("method in ('card', 'sepa_debit', 'bank_transfer', 'cash', 'pos', 'check', 'voucher', 'credit', 'other')"),
            );
            table.check("payment_amount_cents_check", db::raw!("amount_cents > 0"));
            table.check("payment_fee_cents_check", db::raw!("fee_cents >= 0"));
            table.check(
                "payment_status_check",
                db::raw!("status in ('pending', 'succeeded', 'failed', 'cancelled')"),
            );
            table.check("payment_provider_check", db::raw!("provider in ('stripe', 'fake')"));
            table.check("payment_check", db::raw!("fee_cents <= amount_cents"));
            table.check("payment_check1", db::raw!("(provider is null) = (provider_ref is null)"));
            table.check(
                "payment_check2",
                db::raw!("(status <> 'succeeded') or (received_on is not null)"),
            );
            table.check(
                "payment_voucher_payer",
                db::raw!("(method <> 'voucher') or ((payer_organization_id is not null) and (payer_person_id is null))"),
            );
            table.index(["tenant_id", "payer_person_id"]).name("payment_payer");
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 3), ricavato dalla coppia di colonne, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table payment add column payer_party_id uuid generated always as (coalesce(payer_person_id, payer_organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table payment add constraint payment_tenant_id_payer_party_id_fkey foreign key (tenant_id, payer_party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index payment_payer_party_id on payment (tenant_id, payer_party_id)")
        .statement()
        .await?;
    // un solo incasso per riferimento del fornitore
    tx.query("create unique index payment_provider_ref on payment (tenant_id, provider, provider_ref) where (provider_ref is not null)")
        .statement()
        .await?;
    // gli incassi in contanti non ancora in una chiusura di cassa, per chi li ha registrati
    tx.query("create index payment_tenant_id_recorded_by_account_id_idx on payment (tenant_id, recorded_by_account_id) where ((method = 'cash') and (cash_closing_id is null))")
        .statement()
        .await?;

    // Un pagamento può coprire più rate (anche di più figli), una rata può essere pagata in più volte.
    tx.schema()
        .create("payment_allocation", |table| {
            ente(table, "payment_allocation");
            table.uuid("payment_id");
            table.uuid("installment_id");
            table.big_integer("amount_cents");
            table.primary(["tenant_id", "payment_id", "installment_id"]);
            rif(table, "payment_allocation", "payment_id", "payment", false);
            rif(table, "payment_allocation", "installment_id", "installment", false);
            table.check("payment_allocation_amount_cents_check", db::raw!("amount_cents > 0"));
            table
                .index(["tenant_id", "installment_id"])
                .name("payment_allocation_installment");
        })
        .await?;

    tx.schema()
        .create("refund", |table| {
            ente(table, "refund");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("payment_id");
            table.big_integer("amount_cents");
            table.date("refunded_on");
            table.text("provider_ref").nullable();
            table.text("reason");
            table.uuid("created_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.text("method").default("bank_transfer");
            table.uuid("approved_by_account_id").nullable();
            // un rimborso in contanti esce dalla cassa di chi lo fa: entra nella sua chiusura, una volta
            table.uuid("cash_closing_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "refund", "payment_id", "payment", false);
            rif(table, "refund", "created_by_account_id", "account", false);
            rif(table, "refund", "approved_by_account_id", "account", false);
            table.check("refund_amount_cents_check", db::raw!("amount_cents > 0"));
            table.check(
                "refund_method_check",
                db::raw!("method in ('provider', 'bank_transfer', 'cash', 'credit')"),
            );
        })
        .await?;

    tx.schema()
        .create("document_counter", |table| {
            ente(table, "document_counter");
            table.uuid("legal_entity_id");
            table.text("kind");
            table.text("series").default("");
            table.small_integer("year");
            table.integer("last_number");
            table.primary(["tenant_id", "legal_entity_id", "kind", "series", "year"]);
            rif(table, "document_counter", "legal_entity_id", "legal_entity", false);
        })
        .await?;

    tx.schema()
        .create("fiscal_document", |table| {
            ente(table, "fiscal_document");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("kind");
            table.text("series").default("");
            table.small_integer("year");
            table.integer("number");
            table.date("issued_on");
            table.uuid("payment_id").nullable();
            // nota di credito → documento stornato; ricevuta riemessa → quella che sostituisce
            table.uuid("related_document_id").nullable();
            // copie dei dati al momento dell'emissione: l'anagrafica può cambiare dopo
            table.jsonb("issuer");
            // chi paga
            table.jsonb("recipient");
            // il soggetto destinatario, se è in anagrafica (anagrafica unica, fase 4)
            table.uuid("recipient_party_id").nullable();
            // ragazzo 5–18 anni, per le detrazioni sport e musica (art. 15 TUIR)
            table.jsonb("beneficiary").nullable();
            table.jsonb("lines");
            table.big_integer("total_cents");
            table.text("pdf_key").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("document_template_id").nullable();
            table.jsonb("data").nullable();
            table.text("verification_code").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "fiscal_document", "recipient_party_id", "party", false);
            table
                .unique(["tenant_id", "legal_entity_id", "kind", "series", "year", "number"])
                .name("fiscal_document_tenant_id_legal_entity_id_kind_series_year__key");
            table
                .unique(["tenant_id", "verification_code"])
                .name("fiscal_document_verification");
            rif(table, "fiscal_document", "legal_entity_id", "legal_entity", false);
            rif(table, "fiscal_document", "payment_id", "payment", false);
            rif(table, "fiscal_document", "related_document_id", "fiscal_document", false);
            rif(table, "fiscal_document", "document_template_id", "document_template", false);
            table.check(
                "fiscal_document_kind_check",
                db::raw!("kind in ('receipt', 'donation_receipt', 'invoice', 'credit_note')"),
            );
            table.check("fiscal_document_number_check", db::raw!("number > 0"));
            table.check(
                "fiscal_document_check",
                db::raw!("extract(year from issued_on) = (year)::numeric"),
            );
        })
        .await?;
    // una ricevuta per incasso; la riemissione (stornata la precedente) punta a quella che sostituisce
    tx.query("create unique index fiscal_document_receipt on fiscal_document (tenant_id, payment_id) where (kind = 'receipt' and related_document_id is null)")
        .statement()
        .await?;
    // una sola riemissione per ricevuta
    tx.query("create unique index fiscal_document_reissue on fiscal_document (tenant_id, related_document_id) where (kind = 'receipt')")
        .statement()
        .await?;

    tx.schema()
        .create("dunning_log", |table| {
            ente(table, "dunning_log");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("installment_id");
            table.text("kind");
            table.integer("days");
            table.timestamp("sent_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "installment_id", "kind", "days"])
                .name("dunning_log_tenant_id_installment_id_kind_days_key");
            rif(table, "dunning_log", "installment_id", "installment", false);
            table.check(
                "dunning_log_kind_check",
                db::raw!("kind in ('reminder', 'notice', 'escalation', 'late_fee')"),
            );
        })
        .await?;

    tx.schema()
        .create("prepaid_account", |table| {
            ente(table, "prepaid_account");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.uuid("legal_entity_id");
            // `family`: vale anche per gli addebiti dei minori di cui è tutore
            table.text("scope").default("family");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "person_id", "legal_entity_id"])
                .name("prepaid_account_tenant_id_person_id_legal_entity_id_key");
            rif(table, "prepaid_account", "person_id", "person", false);
            rif(table, "prepaid_account", "legal_entity_id", "legal_entity", false);
            table.check("prepaid_account_scope_check", db::raw!("scope in ('person', 'family')"));
        })
        .await?;

    // solo inserimenti: il saldo è la somma
    tx.schema()
        .create("prepaid_entry", |table| {
            ente(table, "prepaid_entry");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("prepaid_account_id");
            table.big_integer("amount_cents");
            table.text("origin");
            table.uuid("payment_id").nullable();
            table.uuid("refund_id").nullable();
            table.text("note").nullable();
            table.timestamp("at").default(adesso());
            table
                .uuid("created_by_account_id")
                .nullable()
                .default(db::raw!("app_setting_uuid('app.account_id')"));
            table.date("expires_on").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "prepaid_entry", "prepaid_account_id", "prepaid_account", false);
            rif(table, "prepaid_entry", "payment_id", "payment", false);
            rif(table, "prepaid_entry", "refund_id", "refund", false);
            table.check("prepaid_entry_amount_cents_check", db::raw!("amount_cents <> 0"));
            table.check(
                "prepaid_entry_origin_check",
                db::raw!("origin in ('prepaid', 'refund', 'transfer', 'modification', 'manual', 'import', 'use', 'expiry')"),
            );
            table
                .index(["tenant_id", "prepaid_account_id"])
                .name("prepaid_entry_tenant_id_prepaid_account_id_idx");
        })
        .await?;

    tx.schema()
        .create("bank_transaction", |table| {
            ente(table, "bank_transaction");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.date("booked_on");
            table.big_integer("amount_cents");
            table.text("description").default("");
            table.text("counterparty").nullable();
            table.text("fingerprint");
            table.uuid("payment_id").nullable();
            table.timestamp("matched_at").nullable();
            table.timestamp("imported_at").default(adesso());
            table.uuid("cash_account_id");
            table.uuid("expense_id").nullable();
            table.uuid("cash_entry_id").nullable();
            table.uuid("cash_transfer_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "cash_account_id", "fingerprint"])
                .name("bank_transaction_tenant_id_cash_account_id_fingerprint_key");
            rif(table, "bank_transaction", "legal_entity_id", "legal_entity", false);
            rif(table, "bank_transaction", "payment_id", "payment", false);
            table.check("bank_transaction_amount_cents_check", db::raw!("amount_cents <> 0"));
            table.check(
                "bank_transaction_check",
                db::raw!("num_nonnulls(payment_id, expense_id, cash_entry_id, cash_transfer_id) <= 1"),
            );
        })
        .await?;
    // un movimento per incasso
    tx.query("create unique index bank_transaction_payment on bank_transaction (tenant_id, payment_id) where (payment_id is not null)")
        .statement()
        .await?;

    tx.schema()
        .create("cash_closing", |table| {
            ente(table, "cash_closing");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.uuid("account_id");
            table.big_integer("expected_cents");
            table.big_integer("counted_cents");
            table.integer("payments");
            table.text("note").nullable();
            table.timestamp("closed_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "cash_closing", "legal_entity_id", "legal_entity", false);
            rif(table, "cash_closing", "account_id", "account", false);
            table.check("cash_closing_counted_cents_check", db::raw!("counted_cents >= 0"));
        })
        .await?;
    tx.schema()
        .alter("payment", |table| {
            rif(table, "payment", "cash_closing_id", "cash_closing", false);
        })
        .await?;
    tx.schema()
        .alter("refund", |table| {
            rif(table, "refund", "cash_closing_id", "cash_closing", false);
        })
        .await?;

    tx.schema()
        .create("cash_account", |table| {
            ente(table, "cash_account");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("kind");
            table.text("name");
            // metodi di incasso e rimborso che entrano o escono da qui (`cash`, `bank_transfer`, `card`…)
            table.jsonb("methods").default("[]");
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            rif(table, "cash_account", "legal_entity_id", "legal_entity", false);
            table.check("cash_account_kind_check", db::raw!("kind in ('cash', 'bank')"));
            table.check(
                "cash_account_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
            table.check(
                "cash_account_methods_check",
                db::raw!("jsonb_typeof(methods) = 'array'"),
            );
        })
        .await?;
    tx.schema()
        .alter("payment", |table| {
            rif(table, "payment", "cash_account_id", "cash_account", false);
        })
        .await?;
    tx.schema()
        .alter("bank_transaction", |table| {
            rif(table, "bank_transaction", "cash_account_id", "cash_account", false);
        })
        .await?;

    tx.schema()
        .create("cash_account_opening", |table| {
            ente(table, "cash_account_opening");
            table.uuid("cash_account_id");
            // saldo all'inizio di questo giorno, di solito il primo dell'esercizio
            table.date("opening_on");
            table.big_integer("opening_cents");
            table.uuid("set_by_account_id").nullable();
            table.primary(["tenant_id", "cash_account_id", "opening_on"]);
            rif(table, "cash_account_opening", "cash_account_id", "cash_account", true);
            rif(table, "cash_account_opening", "set_by_account_id", "account", false);
        })
        .await?;

    // movimenti inseriti a mano (interessi, spese bancarie, entrate senza ricevuta…)
    tx.schema()
        .create("cash_entry", |table| {
            ente(table, "cash_entry");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("cash_account_id");
            table.date("entry_date");
            // positivo entrata, negativo uscita
            table.big_integer("amount_cents");
            table.text("description");
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "cash_entry", "cash_account_id", "cash_account", false);
            rif(table, "cash_entry", "created_by_account_id", "account", false);
            table.check("cash_entry_amount_cents_check", db::raw!("amount_cents <> 0"));
            table.check(
                "cash_entry_description_check",
                db::raw!("length(trim(both from description)) > 0"),
            );
        })
        .await?;
    tx.schema()
        .alter("bank_transaction", |table| {
            rif(table, "bank_transaction", "cash_entry_id", "cash_entry", false);
        })
        .await?;

    tx.schema()
        .create("cash_transfer", |table| {
            ente(table, "cash_transfer");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("from_cash_account_id");
            table.uuid("to_cash_account_id");
            table.big_integer("amount_cents");
            table.date("transferred_on");
            table.text("note").nullable();
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "cash_transfer", "from_cash_account_id", "cash_account", false);
            rif(table, "cash_transfer", "to_cash_account_id", "cash_account", false);
            rif(table, "cash_transfer", "created_by_account_id", "account", false);
            table.check("cash_transfer_amount_cents_check", db::raw!("amount_cents > 0"));
            table.check(
                "cash_transfer_check",
                db::raw!("from_cash_account_id <> to_cash_account_id"),
            );
        })
        .await?;
    tx.schema()
        .alter("bank_transaction", |table| {
            rif(table, "bank_transaction", "cash_transfer_id", "cash_transfer", false);
        })
        .await?;

    tx.schema()
        .create("cost_center", |table| {
            ente(table, "cost_center");
            table.uuid("id").default(db::raw!("uuidv7()"));
            // `section`, `event`, `project`, `fundraising`
            table.text("kind");
            table.text("name");
            table.date("closed_on").nullable();
            table.primary(["tenant_id", "id"]);
            table.check(
                "cost_center_kind_check",
                db::raw!("kind in ('section', 'event', 'project', 'fundraising')"),
            );
            table.check(
                "cost_center_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
        })
        .await?;

    tx.schema()
        .create("cost_center_link", |table| {
            ente(table, "cost_center_link");
            table.text("source");
            table.uuid("source_id");
            table.uuid("cost_center_id");
            table.primary(["tenant_id", "source", "source_id"]);
            rif(table, "cost_center_link", "cost_center_id", "cost_center", false);
        })
        .await?;

    tx.schema()
        .create("expense", |table| {
            ente(table, "expense");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("cash_account_id");
            table.uuid("organization_id").nullable();
            // anagrafica unica (fase 4): in alternativa all'organizzazione
            table.uuid("person_id").nullable();
            table.text("supplier").nullable();
            table.text("description");
            table.big_integer("amount_cents");
            table.date("paid_on");
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "expense", "cash_account_id", "cash_account", false);
            rif(table, "expense", "organization_id", "organization", false);
            rif(table, "expense", "person_id", "person", false);
            table.check(
                "expense_party_check",
                db::raw!("num_nonnulls(person_id, organization_id) <= 1"),
            );
            rif(table, "expense", "created_by_account_id", "account", false);
            table.check(
                "expense_description_check",
                db::raw!("length(trim(both from description)) > 0"),
            );
            table.check("expense_amount_cents_check", db::raw!("amount_cents > 0"));
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 4), ricavato da persona o organizzazione, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table expense add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table expense add constraint expense_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index expense_party_id on expense (tenant_id, party_id)")
        .statement()
        .await?;
    tx.schema()
        .alter("bank_transaction", |table| {
            rif(table, "bank_transaction", "expense_id", "expense", false);
        })
        .await?;

    tx.schema()
        .create("tag", |table| {
            ente(table, "tag");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            table.text("color").nullable();
            // voce del rendiconto per cassa (modello D degli ETS) proposta nell'esportazione [S]
            table.text("report_line").nullable();
            table.timestamp("archived_at").nullable();
            table.primary(["tenant_id", "id"]);
            table.check(
                "tag_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
        })
        .await?;
    // un solo tag per nome (senza badare alle maiuscole) fra quelli non archiviati
    tx.query("create unique index tag_name on tag (tenant_id, lower(name)) where (archived_at is null)")
        .statement()
        .await?;

    // tag e centro di costo di un movimento: `source` è l'origine (`payment`, `payment_fee`, `refund`,
    // `payout_batch`, `expense`, `cash_entry`, `cash_transfer`) e `source_id` la sua riga
    tx.schema()
        .create("tag_link", |table| {
            ente(table, "tag_link");
            table.uuid("tag_id");
            table.text("source");
            table.uuid("source_id");
            table.primary(["tenant_id", "tag_id", "source", "source_id"]);
            rif(table, "tag_link", "tag_id", "tag", true);
            table.index(["tenant_id", "source", "source_id"]).name("tag_link_source");
        })
        .await?;

    // Fatture e preventivi tornano (4/11/2026): l'utente voleva togliere solo l'invio allo SdI.
    // La tabella è quella di 0118; i preventivi tolti da 0139 erano solo dati di prova.
    tx.schema()
        .create("estimate", |table| {
            ente(table, "estimate");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.uuid("organization_id").nullable();
            // anagrafica unica (fase 4): in alternativa all'organizzazione
            table.uuid("person_id").nullable();
            table.small_integer("year");
            table.integer("number");
            table.date("issued_on");
            table.date("valid_until").nullable();
            table.jsonb("lines");
            table.text("notes").nullable();
            table.big_integer("total_cents");
            table.text("status").default("open");
            table.uuid("invoice_id").nullable();
            table.uuid("created_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "legal_entity_id", "year", "number"])
                .name("estimate_tenant_id_legal_entity_id_year_number_key");
            rif(table, "estimate", "legal_entity_id", "legal_entity", false);
            rif(table, "estimate", "organization_id", "organization", false);
            rif(table, "estimate", "person_id", "person", false);
            table.check(
                "estimate_party_check",
                db::raw!("num_nonnulls(person_id, organization_id) = 1"),
            );
            rif(table, "estimate", "invoice_id", "fiscal_document", false);
            rif(table, "estimate", "created_by_account_id", "account", false);
            table.check("estimate_number_check", db::raw!("number > 0"));
            table.check("estimate_notes_check", db::raw!("length(notes) <= 2000"));
            table.check(
                "estimate_status_check",
                db::raw!("status in ('open', 'accepted', 'rejected', 'invoiced')"),
            );
            table.check(
                "estimate_check",
                db::raw!("(valid_until is null) or (valid_until >= issued_on)"),
            );
            table.check(
                "estimate_check1",
                db::raw!("(status = 'invoiced') = (invoice_id is not null)"),
            );
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 4), ricavato da persona o organizzazione, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table estimate add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table estimate add constraint estimate_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index estimate_party_id on estimate (tenant_id, party_id)")
        .statement()
        .await?;

    // Controlla che un pagamento non sia allocato o rimborsato oltre il suo importo e una rata non sia coperta oltre il suo (SQL: il builder non crea funzioni).
    tx.query(
        r#"create function check_money_balance() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // Prossimo numero di un documento fiscale, per entità, tipo, serie e anno (SQL: funzione).
    tx.query(
        r#"create function next_document_number(p_legal_entity uuid, p_kind text, p_series text, p_year smallint) returns integer
    language sql
    as $$
insert into document_counter (legal_entity_id, kind, series, year, last_number)
values (p_legal_entity, p_kind, p_series, p_year, 1)
on conflict (tenant_id, legal_entity_id, kind, series, year)
    do update set last_number = document_counter.last_number + 1
returning last_number
$$;"#,
    )
    .statement()
    .await?;

    // I documenti fiscali non si cancellano né si modificano, salvo chiave del PDF e stato SdI (SQL: funzione).
    tx.query(
        r#"create function fiscal_document_immutable() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // La natura dell'entrata non cambia se l'addebito è già su una ricevuta (SQL: funzione).
    tx.query(
        r#"create function charge_revenue_locked() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // Scadenza del credito prepagato dal giorno italiano della registrazione, esplicito perché la sessione è in UTC (SQL: funzione).
    tx.query(
        r#"create function prepaid_entry_expiry() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // I vincoli di saldo si controllano a fine transazione (SQL: constraint trigger).
    tx.query(
        r#"create constraint trigger payment_allocation_balance
    after insert or update
    on payment_allocation
    deferrable initially deferred
    for each row
    execute function check_money_balance();"#,
    )
    .statement()
    .await?;

    // Idem per i rimborsi (SQL: constraint trigger).
    tx.query(
        r#"create constraint trigger refund_balance
    after insert or update
    on refund
    deferrable initially deferred
    for each row
    execute function check_money_balance();"#,
    )
    .statement()
    .await?;

    // Trigger dei documenti fiscali immutabili (SQL).
    tx.query(
        r#"create trigger fiscal_document_immutable
    before delete or update
    on fiscal_document
    for each row
    execute function fiscal_document_immutable();"#,
    )
    .statement()
    .await?;

    // Trigger della natura dell'entrata bloccata (SQL).
    tx.query(
        r#"create trigger revenue_locked
    before update
    on charge
    for each row
    execute function charge_revenue_locked();"#,
    )
    .statement()
    .await?;

    // Trigger della scadenza del credito (SQL).
    tx.query(
        r#"create trigger expiry
    before insert
    on prepaid_entry
    for each row
    execute function prepaid_entry_expiry();"#,
    )
    .statement()
    .await?;

    // Stato delle rate: pagato, scaduto o aperto, col giorno italiano esplicito (SQL: vista).
    tx.query(
        r#"create view installment_status with (security_invoker=true) as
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
  group by i.tenant_id, i.id, c.person_id, c.section_id;"#,
    )
    .statement()
    .await?;

    Ok(())
}
