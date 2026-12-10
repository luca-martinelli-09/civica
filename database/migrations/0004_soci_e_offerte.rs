//! Soci e tesseramento, tipi di offerta, offerte, opzioni e add-on, iscrizioni, regole e listini.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce
//! per nome; le chiavi primarie `activity*_pkey` delle offerte hanno ora il nome predefinito);
//! restano SQL solo gli indici parziali o con `desc` e i vincoli `nulls not distinct`.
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
        .create("membership_type", |table| {
            ente(table, "membership_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("code");
            table.jsonb("name_i18n");
            table.text("period_kind").default("fixed");
            table.integer("duration_months").default(12);
            // mese-giorno: inizio del periodo fisso e giorno da cui la quota copre anche il periodo dopo
            table.text("fixed_start").nullable();
            table.text("rollover_day").nullable();
            table.jsonb("categories").default("[]");
            table.text("admission_mode").default("board_resolution");
            table.boolean("active").default(true);
            // categorie dei soci minorenni e categoria proposta al compimento dei 18 anni
            table.jsonb("minor_categories").default("[]");
            table.text("adult_category").nullable();
            // La quota associativa come incasso (4/11/2026): il tipo di tessera ha la sua quota, proposta quando
            // si registra il pagamento; un pagamento con importo crea il periodo, l'addebito «Quota associativa»
            // e l'incasso con la ricevuta, come in CiviCRM.
            table.big_integer("fee_cents").nullable();
            // Categorie dei tipi di tessera con un nome (5/11/2026): `categories` resta l'elenco dei codici,
            // che soci, listini e import già usano; `category_names` dà a ogni codice il nome da mostrare.
            table.jsonb("category_names").default("{}");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "legal_entity_id", "code"])
                .name("membership_type_tenant_id_legal_entity_id_code_key");
            rif(table, "membership_type", "legal_entity_id", "legal_entity", false);
            table.check("membership_type_code_check", codice());
            table.check(
                "membership_type_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "membership_type_period_kind_check",
                db::raw!("period_kind in ('fixed', 'rolling')"),
            );
            table.check(
                "membership_type_duration_check",
                db::raw!("duration_months > 0"),
            );
            table.check("membership_type_fixed_start_check", db::raw!("fixed_start ~ '^(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$'"));
            table.check("membership_type_rollover_day_check", db::raw!("rollover_day ~ '^(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$'"));
            table.check(
                "membership_type_categories_check",
                db::raw!("jsonb_typeof(categories) = 'array'"),
            );
            table.check(
                "membership_type_admission_mode_check",
                db::raw!(
                    "admission_mode in ('board_resolution', 'on_payment_with_ratification', 'delegated')"
                ),
            );
            table.check(
                "membership_type_minor_categories_check",
                db::raw!("jsonb_typeof(minor_categories) = 'array'"),
            );
            table.check(
                "membership_type_fee_cents_check",
                db::raw!("fee_cents >= 0"),
            );
            table.check(
                "membership_type_category_names_check",
                db::raw!("jsonb_typeof(category_names) = 'object'"),
            );
            table.check(
                "membership_type_check",
                db::raw!("(period_kind = 'rolling') or (fixed_start is not null)"),
            );
        })
        .await?;

    tx.schema()
        .create("membership_status_rule", |table| {
            ente(table, "membership_status_rule");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            // vuoto = vale per tutti i tipi di tessera dell'entità
            table.uuid("membership_type_id").nullable();
            table.text("code");
            table.jsonb("label_i18n");
            table.text("start_anchor").nullable();
            table.integer("start_offset_months").default(0);
            table.integer("start_offset_days").default(0);
            table.text("end_anchor").nullable();
            table.integer("end_offset_months").default(0);
            table.integer("end_offset_days").default(0);
            table.boolean("is_manual").default(false);
            table.boolean("ends_membership").default(false);
            table.text("end_reason_code").nullable();
            table.boolean("counts_as_member").default(false);
            table.boolean("can_vote").default(false);
            table.boolean("portal_access").default(false);
            table.boolean("card_valid").default(false);
            table.boolean("renewal_reminders").default(true);
            table.integer("sort").default(0);
            table.primary(["tenant_id", "id"]);
            rif(table, "membership_status_rule", "legal_entity_id", "legal_entity", false);
            rif(table, "membership_status_rule", "membership_type_id", "membership_type", false);
            table.check("membership_status_rule_code_check", codice());
            table.check(
                "membership_status_rule_label_i18n_check",
                db::raw!("i18n_ok(label_i18n)"),
            );
            table.check(
                "membership_status_rule_start_anchor_check",
                db::raw!("start_anchor in ('application', 'admission', 'period_start', 'period_end')"),
            );
            table.check(
                "membership_status_rule_end_anchor_check",
                db::raw!("end_anchor in ('application', 'admission', 'period_start', 'period_end')"),
            );
            table.check(
                "membership_status_rule_check",
                db::raw!("is_manual = (start_anchor is null)"),
            );
            table.check(
                "membership_status_rule_check1",
                db::raw!("(not ends_membership) or is_manual"),
            );
            table.check(
                "membership_status_rule_check2",
                db::raw!("(not ends_membership) or (end_reason_code is not null)"),
            );
        })
        .await?;
    // una regola per codice e tipo di tessera, anche col tipo vuoto
    tx.query(
        "alter table membership_status_rule add constraint membership_status_rule_tenant_id_legal_entity_id_membership_key unique nulls not distinct (tenant_id, legal_entity_id, membership_type_id, code)",
    )
    .statement()
    .await?;

    // Libro soci.
    tx.schema()
        .create("membership", |table| {
            ente(table, "membership");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            // il socio: una persona o un ente (anagrafica unica, fase 5), mai entrambi
            table.uuid("person_id").nullable();
            table.uuid("organization_id").nullable();
            // chi vota e firma per l'ente socio
            table.uuid("representative_person_id").nullable();
            table.integer("member_number");
            table.text("category");
            table.date("admitted_on").nullable();
            table.text("admission_ref").nullable();
            table.uuid("application_id").nullable();
            table.date("ended_on").nullable();
            table.text("end_reason").nullable();
            table.text("end_ref").nullable();
            table.small_integer("admitted_year").nullable();
            table.small_integer("member_since_year").nullable();
            table.uuid("membership_type_id").nullable();
            table.text("status_code").nullable();
            table.boolean("status_is_manual").default(false);
            table.jsonb("custom").default("{}");
            table.date("ratified_on").nullable();
            // rapporto associativo, nel QR; la verifica pubblica dice se la tessera vale oggi.
            table.text("card_code").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "legal_entity_id", "member_number"])
                .name("membership_tenant_id_legal_entity_id_member_number_key");
            rif(table, "membership", "legal_entity_id", "legal_entity", false);
            rif(table, "membership", "person_id", "person", false);
            rif(table, "membership", "organization_id", "organization", false);
            rif(table, "membership", "representative_person_id", "person", false);
            rif(table, "membership", "membership_type_id", "membership_type", false);
            table.check(
                "membership_party_check",
                db::raw!("num_nonnulls(person_id, organization_id) = 1"),
            );
            table.check(
                "membership_representative_check",
                db::raw!("(organization_id is null) = (representative_person_id is null)"),
            );
            table.check(
                "membership_member_number_check",
                db::raw!("member_number > 0"),
            );
            table.check(
                "membership_admitted_year_check",
                db::raw!("(admitted_year >= 1800) and (admitted_year <= 2200)"),
            );
            table.check(
                "membership_member_since_year_check",
                db::raw!("(member_since_year >= 1800) and (member_since_year <= 2200)"),
            );
            table.check(
                "membership_check",
                db::raw!("(ended_on is null) = (end_reason is null)"),
            );
            table.check(
                "membership_check1",
                db::raw!("(ended_on is null) or (ended_on >= admitted_on)"),
            );
            table.check(
                "membership_admission_known",
                db::raw!("(admitted_on is not null) or (admitted_year is not null)"),
            );
            table.check(
                "membership_admission_year",
                db::raw!(
                    "(admitted_on is null) or (admitted_year is null) or ((admitted_year)::numeric = extract(year from admitted_on))"
                ),
            );
        })
        .await?;
    // SQL: il soggetto socio, ricavato da persona o ente, con la sua chiave verso party
    tx.query(
        "alter table membership add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table membership add constraint membership_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    // un solo rapporto associativo aperto per soggetto ed entità
    tx.query(
        "create unique index membership_active on membership (tenant_id, legal_entity_id, party_id) where (ended_on is null)",
    )
    .statement()
    .await?;
    // il codice della tessera è unico nell'ente, se c'è
    tx.query(
        "create unique index membership_card_code on membership (tenant_id, card_code) where (card_code is not null)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("membership_period", |table| {
            ente(table, "membership_period");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("membership_id");
            table.uuid("membership_type_id");
            table.date("starts_on");
            table.date("ends_on");
            // l'addebito della quota arriva con F4; per ora il periodo si registra a mano o da import
            table.text("source").default("manual");
            table.timestamp("created_at").default(adesso());
            table.uuid("charge_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "membership_period", "membership_id", "membership", true);
            rif(table, "membership_period", "membership_type_id", "membership_type", false);
            table.check(
                "membership_period_source_check",
                db::raw!("source in ('payment', 'manual', 'import')"),
            );
            table.check(
                "membership_period_check",
                db::raw!("ends_on >= starts_on"),
            );
        })
        .await?;
    // i periodi di un rapporto, dal più recente
    tx.query(
        "create index membership_period_tenant_id_membership_id_ends_on_idx on membership_period (tenant_id, membership_id, ends_on desc)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("membership_status_change", |table| {
            ente(table, "membership_status_change");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("membership_id");
            table.text("from_code").nullable();
            table.text("to_code").nullable();
            table.timestamp("changed_at").default(adesso());
            // null = calcolo automatico
            table
                .uuid("by_account_id")
                .nullable()
                .default(db::raw!("app_setting_uuid('app.account_id')"));
            table.text("reason");
            table.text("ref").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "membership_status_change", "membership_id", "membership", true);
        })
        .await?;
    // i cambi di stato di un rapporto, dal più recente
    tx.query(
        "create index membership_status_change_tenant_id_membership_id_changed_at_idx on membership_status_change (tenant_id, membership_id, changed_at desc)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("membership_application", |table| {
            ente(table, "membership_application");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            // chi chiede: una persona o un ente col suo rappresentante, mai entrambi
            table.uuid("person_id").nullable();
            table.uuid("organization_id").nullable();
            table.uuid("representative_person_id").nullable();
            table.timestamp("submitted_at").default(adesso());
            table.uuid("submitted_by_account_id").nullable();
            table.text("status").default("pending");
            table.date("decided_on").nullable();
            // riferimento alla delibera del consiglio direttivo
            table.text("decision_ref").nullable();
            table.text("rejection_reason").nullable();
            table.uuid("membership_type_id").nullable();
            table.text("category").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "membership_application", "legal_entity_id", "legal_entity", false);
            rif(table, "membership_application", "person_id", "person", false);
            rif(table, "membership_application", "organization_id", "organization", false);
            rif(table, "membership_application", "representative_person_id", "person", false);
            rif(table, "membership_application", "submitted_by_account_id", "account", false);
            table.check(
                "membership_application_party_check",
                db::raw!("num_nonnulls(person_id, organization_id) = 1"),
            );
            table.check(
                "membership_application_representative_check",
                db::raw!("(organization_id is null) = (representative_person_id is null)"),
            );
            rif(table, "membership_application", "membership_type_id", "membership_type", false);
            table.check(
                "membership_application_status_check",
                db::raw!("status in ('pending', 'approved', 'rejected', 'withdrawn')"),
            );
            table.check(
                "membership_application_check",
                db::raw!("(status in ('approved', 'rejected')) = (decided_on is not null)"),
            );
        })
        .await?;
    // SQL: il soggetto, ricavato da persona o ente (anagrafica unica, fase 5), con la chiave verso party
    tx.query(
        "alter table membership_application add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table membership_application add constraint membership_application_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index membership_application_party_id on membership_application (tenant_id, party_id)")
        .statement()
        .await?;
    tx.schema()
        .alter("membership", |table| {
            rif(table, "membership", "application_id", "membership_application", false);
        })
        .await?;

    tx.schema()
        .create("membership_fee_rate", |table| {
            ente(table, "membership_fee_rate");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.small_integer("fiscal_year");
            table.text("category");
            table.big_integer("amount_cents");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "legal_entity_id", "fiscal_year", "category"])
                .name("membership_fee_rate_tenant_id_legal_entity_id_fiscal_year_c_key");
            rif(table, "membership_fee_rate", "legal_entity_id", "legal_entity", false);
            table.check(
                "membership_fee_rate_amount_cents_check",
                db::raw!("amount_cents >= 0"),
            );
        })
        .await?;

    tx.schema()
        .create("card", |table| {
            ente(table, "card");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.uuid("affiliation_body_id");
            table.uuid("section_id").nullable();
            table.uuid("season_id").nullable();
            table.text("card_number").nullable();
            table.text("card_type").nullable();
            table.date("valid_from");
            table.date("valid_to");
            table.text("insurance").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "card", "person_id", "person", false);
            rif(table, "card", "affiliation_body_id", "affiliation_body", false);
            rif(table, "card", "section_id", "section", false);
            rif(table, "card", "season_id", "season", false);
            table.check("card_check", db::raw!("valid_to >= valid_from"));
        })
        .await?;

    tx.schema()
        .create("offer_type", |table| {
            ente(table, "offer_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.text("delivery");
            // [ { code, label, counts_as_present, counts_as_absence } ]
            table.jsonb("attendance_states").nullable();
            // [ { code, label, counts_as_held, generates_recovery, counts_as_absence } ]
            table.jsonb("occurrence_states").nullable();
            table.boolean("active").default(true);
            table.text("guardian_signature_rule").nullable();
            table.jsonb("dunning_policy").nullable();
            table.jsonb("suspension_policy").nullable();
            table.text("deduction_rule_code").nullable();
            // sovrascrivibile dall'offerta. `mode` none | pro_rata_time (con `unit` day o month);
            // `retention` { amount_cents | percent } facoltativa. Le voci non rimborsabili restano escluse.
            table.jsonb("refund_policy").nullable();
            table.jsonb("occurrence_policy").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("offer_type_tenant_id_code_key");
            table
                .foreign(["deduction_rule_code"])
                .references("platform.tax_rule", ["code"])
                .name("offer_type_deduction_rule_code_fkey");
            table.check("offer_type_code_check", codice());
            table.check(
                "offer_type_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "offer_type_delivery_check",
                db::raw!("delivery in ('group', 'individual', 'shifts', 'membership')"),
            );
            table.check(
                "offer_type_attendance_states_check",
                db::raw!("jsonb_typeof(attendance_states) = 'array'"),
            );
            table.check(
                "offer_type_occurrence_states_check",
                db::raw!("jsonb_typeof(occurrence_states) = 'array'"),
            );
            table.check(
                "offer_type_guardian_signature_rule_check",
                db::raw!("guardian_signature_rule in ('one', 'one_with_declaration', 'both')"),
            );
            table.check(
                "offer_type_occurrence_policy_check",
                db::raw!("jsonb_typeof(occurrence_policy) = 'object'"),
            );
        })
        .await?;

    tx.schema()
        .create("offer", |table| {
            ente(table, "activity");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("section_id");
            table.uuid("season_id").nullable();
            table.jsonb("name_i18n");
            table.jsonb("description_i18n").nullable();
            table.integer("capacity").nullable();
            table.boolean("waitlist_enabled").default(true);
            table.boolean("requires_approval").default(false);
            table.date("starts_on").nullable();
            table.date("ends_on").nullable();
            table.text("status").default("draft");
            table.text("code").nullable();
            table.uuid("offer_type_id").nullable();
            // [ { from, to, condition } ]: a chi vale ogni finestra (grammatica delle condizioni)
            table.jsonb("enrollment_windows").default("[]");
            table.integer("waitlist_offer_hours").nullable();
            table.jsonb("custom").default("{}");
            table.timestamp("deleted_at").nullable();
            table.text("guardian_signature_rule").nullable();
            table.jsonb("dunning_policy").nullable();
            table.jsonb("suspension_policy").nullable();
            table.jsonb("refund_policy").nullable();
            table.jsonb("occurrence_policy").nullable();
            table.jsonb("pass_rule").nullable();
            // Kit dell'iscrizione: le categorie di beni (lo strumento, la giacca della divisa) che ogni iscritto
            // dell'offerta riceve; l'offerta mostra chi non ha ancora una consegna aperta per ognuna.
            table.jsonb("loan_kit").default("[]");
            table.primary(["tenant_id", "id"]);
            fk(table, "activity_tenant_id_section_id_fkey", "section_id", "section", false);
            fk(table, "activity_tenant_id_season_id_fkey", "season_id", "season", false);
            table
                .unique(["tenant_id", "code"])
                .name("offer_code_unique");
            rif(table, "offer", "offer_type_id", "offer_type", false);
            table.check("activity_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check(
                "activity_description_i18n_check",
                db::raw!("(description_i18n is null) or i18n_ok(description_i18n)"),
            );
            table.check("activity_capacity_check", db::raw!("capacity > 0"));
            table.check(
                "activity_status_check",
                db::raw!("status in ('draft', 'published', 'closed', 'archived')"),
            );
            table.check("offer_code_check", codice());
            table.check(
                "offer_enrollment_windows_check",
                db::raw!("jsonb_typeof(enrollment_windows) = 'array'"),
            );
            table.check(
                "offer_waitlist_offer_hours_check",
                db::raw!("waitlist_offer_hours > 0"),
            );
            table.check(
                "offer_guardian_signature_rule_check",
                db::raw!("guardian_signature_rule in ('one', 'one_with_declaration', 'both')"),
            );
            table.check(
                "offer_occurrence_policy_check",
                db::raw!("jsonb_typeof(occurrence_policy) = 'object'"),
            );
            table.check(
                "offer_pass_rule_check",
                db::raw!("jsonb_typeof(pass_rule) = 'object'"),
            );
            table.check("activity_check1", db::raw!("ends_on >= starts_on"));
        })
        .await?;
    tx.schema()
        .alter("role_assignment", |table| {
            fk(
                table,
                "role_assignment_tenant_id_activity_id_fkey",
                "offer_id",
                "offer",
                false,
            );
        })
        .await?;

    tx.schema()
        .create("offer_schedule", |table| {
            ente(table, "activity_schedule");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_id");
            // ora locale Europe/Rome
            table.date_time("dtstart");
            table.integer("duration_minutes");
            table.text("rrule").nullable();
            table.jsonb("exdates").default("[]");
            table.text("location").nullable();
            table.uuid("space_id").nullable();
            table.uuid("staff_person_id").nullable();
            table.primary(["tenant_id", "id"]);
            fk(
                table,
                "activity_schedule_tenant_id_activity_id_fkey",
                "offer_id",
                "offer",
                true,
            );
            rif(table, "offer_schedule", "staff_person_id", "person", false);
            table.check(
                "activity_schedule_duration_check",
                db::raw!("duration_minutes > 0"),
            );
            table.check(
                "offer_schedule_exdates_check",
                db::raw!("jsonb_typeof(exdates) = 'array'"),
            );
        })
        .await?;

    tx.schema()
        .create("offer_staff", |table| {
            ente(table, "activity_staff");
            table.uuid("offer_id");
            table.uuid("person_id");
            table.text("role");
            table.primary(["tenant_id", "offer_id", "person_id", "role"]);
            fk(
                table,
                "activity_staff_tenant_id_activity_id_fkey",
                "offer_id",
                "offer",
                true,
            );
            rif(table, "activity_staff", "person_id", "person", false);
            table.check(
                "activity_staff_role_check",
                db::raw!("role in ('head_coach', 'coach', 'assistant', 'manager', 'companion')"),
            );
        })
        .await?;

    tx.schema()
        .create("offer_teacher", |table| {
            ente(table, "offer_teacher");
            table.uuid("offer_id");
            table.uuid("person_id");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "offer_id", "person_id"]);
            rif(table, "offer_teacher", "offer_id", "offer", true);
            rif(table, "offer_teacher", "person_id", "person", false);
        })
        .await?;

    tx.schema()
        .create("offer_price", |table| {
            ente(table, "activity_price");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_id");
            table.text("kind").nullable();
            table.jsonb("label_i18n");
            table.big_integer("amount_cents");
            table.uuid("installment_plan_id").nullable();
            table.boolean("mandatory").default(true);
            // voce di listino: codice, voce d'entrata o natura, sconti, rimborso, prezzo libero, categoria
            table.text("code");
            table.uuid("revenue_category_id").nullable();
            table.text("revenue_nature_code").nullable();
            table.boolean("discountable").default(true);
            table.boolean("refundable").default(true);
            // conta nella detrazione del tipo di offerta: il corso sì, la quota associativa o l'assicurazione no
            table.boolean("deductible").default(false);
            table.big_integer("pay_what_you_want_min_cents").nullable();
            table.text("participant_category").nullable();
            table.small_integer("sort").default(0);
            table.jsonb("section_split").nullable();
            table.uuid("membership_type_id").nullable();
            table.text("membership_category").nullable();
            table.primary(["tenant_id", "id"]);
            fk(
                table,
                "activity_price_tenant_id_activity_id_fkey",
                "offer_id",
                "offer",
                true,
            );
            table
                .unique(["tenant_id", "offer_id", "code"])
                .name("offer_price_code");
            table
                .foreign(["revenue_nature_code"])
                .references("platform.revenue_nature", ["code"])
                .name("offer_price_revenue_nature_code_fkey");
            rif(table, "offer_price", "membership_type_id", "membership_type", false);
            table.check(
                "activity_price_label_i18n_check",
                db::raw!("i18n_ok(label_i18n)"),
            );
            table.check(
                "activity_price_amount_cents_check",
                db::raw!("amount_cents >= 0"),
            );
            table.check("offer_price_code_check", codice());
            table.check(
                "offer_price_pay_what_you_want_min_cents_check",
                db::raw!("pay_what_you_want_min_cents >= 0"),
            );
            table.check(
                "offer_price_section_split_check",
                db::raw!("jsonb_typeof(section_split) = 'array'"),
            );
            table.check(
                "offer_price_revenue",
                db::raw!("(revenue_category_id is null) <> (revenue_nature_code is null)"),
            );
        })
        .await?;

    tx.schema()
        .create("offer_option", |table| {
            ente(table, "offer_option");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_id");
            table.text("code");
            table.jsonb("label_i18n");
            table.small_integer("min_choices").default(1);
            table.small_integer("max_choices").default(1);
            // opzione ripetuta per ogni scelta di un'altra (un laboratorio per ogni settimana)
            table.uuid("per_choice_of_option_id").nullable();
            table.integer("sort").default(0);
            // Regole comuni delle opzioni, senza scrivere codice: la stessa scelta (per etichetta) una volta
            // sola fra le scelte madri (lo stesso laboratorio in una settimana sola), e un minimo di scelte
            // madri consecutive per una scelta (danza: almeno due settimane di fila).
            table.boolean("no_repeat").default(false);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "offer_id", "code"])
                .name("offer_option_tenant_id_offer_id_code_key");
            rif(table, "offer_option", "offer_id", "offer", true);
            rif(table, "offer_option", "per_choice_of_option_id", "offer_option", false);
            table.check("offer_option_code_check", codice());
            table.check(
                "offer_option_label_i18n_check",
                db::raw!("i18n_ok(label_i18n)"),
            );
            table.check(
                "offer_option_min_choices_check",
                db::raw!("min_choices >= 0"),
            );
            table.check(
                "offer_option_check",
                db::raw!("(max_choices >= min_choices) and (max_choices > 0)"),
            );
        })
        .await?;

    tx.schema()
        .create("offer_option_choice", |table| {
            ente(table, "offer_option_choice");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_option_id");
            table.text("code");
            table.jsonb("label_i18n");
            // supplemento, o riduzione se negativo (es. mezza giornata)
            table.big_integer("price_cents").default(0);
            table.integer("capacity").nullable();
            // vale solo insieme a questa scelta dell'opzione da cui dipende (il laboratorio di una settimana)
            table.uuid("parent_choice_id").nullable();
            table.integer("sort").default(0);
            table.small_integer("min_consecutive").nullable();
            // Formule di un corso (5/11/2026): una scelta di un'opzione dice se chi la sceglie partecipa alle
            // lezioni collettive (es. «Solo individuale» no). Di partenza sì: nessun corso cambia.
            table.boolean("in_group_lessons").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "offer_option_id", "code"])
                .name("offer_option_choice_tenant_id_offer_option_id_code_key");
            rif(table, "offer_option_choice", "offer_option_id", "offer_option", true);
            rif(table, "offer_option_choice", "parent_choice_id", "offer_option_choice", false);
            table.check("offer_option_choice_code_check", codice());
            table.check(
                "offer_option_choice_label_i18n_check",
                db::raw!("i18n_ok(label_i18n)"),
            );
            table.check(
                "offer_option_choice_capacity_check",
                db::raw!("capacity > 0"),
            );
            table.check(
                "offer_option_choice_min_consecutive_check",
                db::raw!("min_consecutive >= 2"),
            );
        })
        .await?;

    tx.schema()
        .create("offer_addon", |table| {
            ente(table, "offer_addon");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_id");
            table.uuid("addon_offer_id");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "offer_id", "addon_offer_id"])
                .name("offer_addon_tenant_id_offer_id_addon_offer_id_key");
            rif(table, "offer_addon", "offer_id", "offer", false);
            rif(table, "offer_addon", "addon_offer_id", "offer", false);
            table.check("offer_addon_check", db::raw!("offer_id <> addon_offer_id"));
            table
                .index(["tenant_id", "addon_offer_id"])
                .name("offer_addon_tenant_id_addon_offer_id_idx");
        })
        .await?;

    tx.schema()
        .create("requirement_rule", |table| {
            ente(table, "requirement_rule");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_type_id").nullable();
            table.uuid("offer_id").nullable();
            table.text("code");
            table.jsonb("name_i18n");
            // categoria di partecipante a cui si applica; vuota = tutte
            table.text("category").nullable();
            table.jsonb("condition");
            table.text("severity").default("warn");
            table.integer("sort").default(0);
            // Regole d'iscrizione scritte: un'espressione (MiniJinja isolata, come le formule di prezzo) al
            // posto della condizione, vera quando la regola è rispettata; vede persona e scelte dell'iscrizione.
            table.text("script").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "requirement_rule", "offer_type_id", "offer_type", true);
            rif(table, "requirement_rule", "offer_id", "offer", true);
            table.check("requirement_rule_code_check", codice());
            table.check(
                "requirement_rule_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "requirement_rule_severity_check",
                db::raw!("severity in ('info', 'warn', 'approval', 'waitlist', 'block')"),
            );
            table.check(
                "requirement_rule_script_check",
                db::raw!("length(script) <= 2000"),
            );
            table.check(
                "requirement_rule_check",
                db::raw!("num_nonnulls(offer_type_id, offer_id) = 1"),
            );
        })
        .await?;
    // un codice per tipo di offerta o per offerta, anche con uno dei due vuoto
    tx.query(
        "alter table requirement_rule add constraint requirement_rule_tenant_id_offer_type_id_offer_id_code_key unique nulls not distinct (tenant_id, offer_type_id, offer_id, code)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("enrollment", |table| {
            ente(table, "enrollment");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_id");
            table.uuid("person_id");
            table.text("status").default("pending_payment");
            table.text("channel").default("online");
            table.uuid("enrolled_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.timestamp("waitlisted_at").nullable();
            table.timestamp("activated_at").nullable();
            table.timestamp("withdrawn_at").nullable();
            table.text("withdrawal_reason").nullable();
            table.text("participant_category").nullable();
            table.jsonb("custom").default("{}");
            table.date("ended_on").nullable();
            table.timestamp("place_offered_until").nullable();
            table.uuid("parent_enrollment_id").nullable();
            table.uuid("transferred_from_enrollment_id").nullable();
            // la condizione su `enrollment.promo_code`.
            table.text("promo_code").nullable();
            table.primary(["tenant_id", "id"]);
            fk(table, "enrollment_tenant_id_activity_id_fkey", "offer_id", "offer", false);
            rif(table, "enrollment", "person_id", "person", false);
            rif(table, "enrollment", "enrolled_by_account_id", "account", false);
            rif(table, "enrollment", "parent_enrollment_id", "enrollment", false);
            rif(table, "enrollment", "transferred_from_enrollment_id", "enrollment", false);
            table.check(
                "enrollment_status_check",
                db::raw!(
                    "status in ('pending_payment', 'pending_approval', 'pending_signature', 'waitlisted', 'place_offered', 'active', 'trial', 'suspended', 'withdrawn', 'transferred', 'rejected')"
                ),
            );
            table.check(
                "enrollment_channel_check",
                db::raw!("channel in ('online', 'desk', 'import')"),
            );
            table.check(
                "enrollment_promo_code_check",
                db::raw!("(promo_code is null) or (promo_code ~ '^[A-Z0-9_-]{{1,40}}$')"),
            );
            table
                .index(["tenant_id", "person_id"])
                .name("enrollment_person");
            table
                .index(["tenant_id", "offer_id", "status", "waitlisted_at"])
                .name("enrollment_tenant_id_offer_id_status_waitlisted_at_idx");
        })
        .await?;
    // una sola iscrizione viva per offerta e persona
    tx.query(
        "create unique index enrollment_alive on enrollment (tenant_id, offer_id, person_id) where (status not in ('withdrawn', 'transferred', 'rejected'))",
    )
    .statement()
    .await?;
    // i posti offerti, per trovare quelli scaduti
    tx.query(
        "create index enrollment_tenant_id_place_offered_until_idx on enrollment (tenant_id, place_offered_until) where (status = 'place_offered')",
    )
    .statement()
    .await?;
    // le iscrizioni figlie di un'altra
    tx.query(
        "create index enrollment_tenant_id_parent_enrollment_id_idx on enrollment (tenant_id, parent_enrollment_id) where (parent_enrollment_id is not null)",
    )
    .statement()
    .await?;
    tx.schema()
        .alter("document_request", |table| {
            rif(table, "document_request", "enrollment_id", "enrollment", false);
        })
        .await?;

    tx.schema()
        .create("enrollment_option", |table| {
            ente(table, "enrollment_option");
            table.uuid("enrollment_id");
            table.uuid("offer_option_choice_id");
            table.small_integer("quantity").default(1);
            table.timestamp("removed_at").nullable();
            table.primary(["tenant_id", "enrollment_id", "offer_option_choice_id"]);
            rif(table, "enrollment_option", "enrollment_id", "enrollment", true);
            rif(table, "enrollment_option", "offer_option_choice_id", "offer_option_choice", false);
            table.check(
                "enrollment_option_quantity_check",
                db::raw!("quantity > 0"),
            );
        })
        .await?;

    tx.schema()
        .create("enrollment_suspension", |table| {
            ente(table, "enrollment_suspension");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("enrollment_id");
            table.date("starts_on");
            table.date("ends_on").nullable();
            table.text("reason");
            table.text("effect");
            // lo stato a cui torna l'iscrizione alla ripresa
            table.text("previous_status");
            table.timestamp("resumed_at").nullable();
            table.timestamp("created_at").default(adesso());
            table
                .uuid("created_by_account_id")
                .nullable()
                .default(db::raw!("app_setting_uuid('app.account_id')"));
            table.primary(["tenant_id", "id"]);
            rif(table, "enrollment_suspension", "enrollment_id", "enrollment", false);
            table.check(
                "enrollment_suspension_reason_check",
                db::raw!("reason <> ''"),
            );
            table.check(
                "enrollment_suspension_effect_check",
                db::raw!("effect in ('shift', 'due', 'reduce')"),
            );
            table.check(
                "enrollment_suspension_check",
                db::raw!("(ends_on is null) or (ends_on >= starts_on)"),
            );
            table
                .index(["tenant_id", "enrollment_id"])
                .name("enrollment_suspension_tenant_id_enrollment_id_idx");
        })
        .await?;

    tx.schema()
        .create("price_rule", |table| {
            ente(table, "price_rule");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.jsonb("condition").default("{\"all\": []}");
            table.jsonb("effect");
            // false: sconto non cumulabile, vince solo se conviene più della somma degli altri
            table.boolean("combinable").default(true);
            table.integer("priority").default(0);
            table.date("valid_from").nullable();
            table.date("valid_to").nullable();
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("price_rule_tenant_id_code_key");
            table.check("price_rule_code_check", codice());
            table.check(
                "price_rule_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "price_rule_check",
                db::raw!("(valid_to is null) or (valid_from is null) or (valid_to >= valid_from)"),
            );
        })
        .await?;

    // Tariffari (7/11/2026): più tariffe a scelta per chi prenota uno spazio, come i biglietti di un
    // museo («2 interi, 1 ridotto»). Ogni tariffa ha il prezzo a persona e una condizione facoltativa
    // su chi prenota (socio, gruppo, età, iscrizioni). Uno spazio col tariffario lo usa al posto delle
    // sue tariffe automatiche.
    tx.schema()
        .create("price_list", |table| {
            ente(table, "price_list");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.text("name");
            table
                .text("revenue_nature_code")
                .default("specific_consideration");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("price_list_tenant_id_code_key");
            table
                .foreign(["revenue_nature_code"])
                .references("platform.revenue_nature", ["code"])
                .name("price_list_revenue_nature_code_fkey");
            table.check("price_list_code_check", codice());
            table.check(
                "price_list_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
        })
        .await?;

    tx.schema()
        .create("price_list_item", |table| {
            ente(table, "price_list_item");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("price_list_id");
            table.text("code");
            table.text("label");
            table.big_integer("amount_cents");
            // sui fatti di chi prenota (grammatica delle condizioni); null = per tutti
            table.jsonb("condition").nullable();
            table.small_integer("sort").default(0);
            // Posti per tariffa e un codice per persona (7/11/2026). Una tariffa del tariffario può avere i
            // suoi posti per turno (20 VIP oltre ai posti dello spazio). Uno spazio può dare un codice a ogni
            // persona della prenotazione: all'ingresso ognuno passa col suo, e il codice della prenotazione
            // fa passare chi non è ancora entrato.
            table.integer("capacity").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "price_list_id", "code"])
                .name("price_list_item_tenant_id_price_list_id_code_key");
            rif(table, "price_list_item", "price_list_id", "price_list", true);
            table.check("price_list_item_code_check", codice());
            table.check(
                "price_list_item_label_check",
                db::raw!("length(trim(both from label)) > 0"),
            );
            table.check(
                "price_list_item_amount_cents_check",
                db::raw!("amount_cents >= 0"),
            );
            table.check(
                "price_list_item_capacity_check",
                db::raw!("capacity > 0"),
            );
        })
        .await?;
    Ok(())
}
