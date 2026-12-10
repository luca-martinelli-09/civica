//! Organi, cariche, compiti; staff, compensi, rimborsi spese, tutela dei minori, pratiche.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce per
//! nome); restano SQL gli indici parziali o su espressione e le chiavi esterne con
//! `on delete set null (colonna)`.
use laravel::db::schema::Blueprint;
use laravel::db::{self, AnyTransaction, Raw};

/// Adesso in UTC: il default degli istanti, `timestamp` senza fuso come in Laravel.
fn adesso() -> Raw {
    db::raw!("(now() at time zone 'utc')")
}

/// Il giorno di oggi in Italia, il default delle date.
fn oggi() -> Raw {
    db::raw!("((now() at time zone 'Europe/Rome')::date)")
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
        .create("body_type", |table| {
            ente(table, "body_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            // `members` (soci con diritto di voto) o `offices` (titolari delle cariche)
            table.text("members_from").default("offices");
            table.primary(["tenant_id", "id"]);
            table.unique(["tenant_id", "code"]).name("body_type_tenant_id_code_key");
            table.check("body_type_code_check", codice());
            table.check("body_type_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check(
                "body_type_members_from_check",
                db::raw!("members_from in ('members', 'offices')"),
            );
        })
        .await?;

    tx.schema()
        .create("body", |table| {
            ente(table, "body");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.uuid("legal_entity_id");
            table.uuid("body_type_id");
            table.jsonb("name_i18n");
            // Organi nella pagina trasparenza: l'ente sceglie quali pubblicare; per ognuno le cariche
            // dell'anno con il compenso annuo (0 = a titolo gratuito).
            table.boolean("published").default(false);
            table.primary(["tenant_id", "id"]);
            table.unique(["tenant_id", "code"]).name("body_tenant_id_code_key");
            rif(table, "body", "legal_entity_id", "legal_entity", false);
            rif(table, "body", "body_type_id", "body_type", false);
            table.check("body_code_check", codice());
            table.check("body_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
        })
        .await?;

    tx.schema()
        .create("office", |table| {
            ente(table, "office");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("body_id");
            table.uuid("person_id");
            // codice dell'elenco `office_roles` (presidente, vicepresidente, tesoriere, consigliere…)
            table.text("role");
            // chi l'ha eletto o nominato, come si scrive nel libro delle adunanze (es. «Assemblea dei soci del
            // 12/04/2025»): le adunanze stanno su un libro a parte
            table.text("appointed_by").nullable();
            table.date("starts_on").default(oggi());
            table.date("term_ends_on").nullable();
            table.date("runts_notified_on").nullable();
            table.date("ended_on").nullable();
            table.text("end_reason").nullable();
            table.big_integer("compensation_cents").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "office", "body_id", "body", false);
            rif(table, "office", "person_id", "person", false);
            table.check("office_check", db::raw!("(ended_on is null) or (ended_on >= starts_on)"));
            table.check("office_compensation_cents_check", db::raw!("compensation_cents >= 0"));
        })
        .await?;
    // le cariche in corso di un organo
    tx.query("create index office_tenant_id_body_id_idx on office (tenant_id, body_id) where (ended_on is null)")
        .statement()
        .await?;
    tx.schema()
        .alter("role_assignment", |table| {
            rif(table, "role_assignment", "office_id", "office", false);
        })
        .await?;

    // Progetti e cose da fare: un progetto raggruppa le cose da fare e ha i suoi stati; le cose da fare
    // senza progetto stanno nella lista personale dell'ente, con gli stati dell'ente (project_id nullo).
    tx.schema()
        .create("project", |table| {
            ente(table, "project");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            table.text("description").nullable();
            table.text("color").nullable();
            table.text("icon").nullable();
            table.timestamp("archived_at").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "project", "created_by_account_id", "account", false);
            table.check("project_name_check", db::raw!("length(trim(both from name)) > 0"));
            table.check("project_color_check", db::raw!("color ~ '^#[0-9a-f]{{6}}$'"));
        })
        .await?;

    tx.schema()
        .create("task_status", |table| {
            ente(table, "task_status");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("project_id").nullable();
            table.text("name");
            // aperto, in attesa o chiuso: la chiusura mette `closed_at` alla cosa da fare
            table.text("category");
            table.integer("position");
            table.primary(["tenant_id", "id"]);
            rif(table, "task_status", "project_id", "project", true);
            table.check(
                "task_status_category_check",
                db::raw!("category in ('open', 'waiting', 'closed')"),
            );
        })
        .await?;
    // il nome è unico per progetto (o fra gli stati dell'ente), senza badare alle maiuscole
    tx.query("create unique index task_status_name on task_status (tenant_id, coalesce(project_id, '00000000-0000-0000-0000-000000000000'), lower(name))")
        .statement()
        .await?;

    tx.schema()
        .create("task", |table| {
            ente(table, "task");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("project_id").nullable();
            table.text("title");
            table.text("description").nullable();
            table.uuid("status_id");
            table.date("due_on").nullable();
            table.integer("position").default(0);
            table.timestamp("closed_at").nullable();
            table.uuid("closed_by_person_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "task", "project_id", "project", true);
            rif(table, "task", "status_id", "task_status", false);
            rif(table, "task", "closed_by_person_id", "person", false);
            rif(table, "task", "created_by_account_id", "account", false);
            table.index(["tenant_id", "project_id"]).name("task_tenant_id_project_id_idx");
            table.check("task_title_check", db::raw!("length(trim(both from title)) > 0"));
        })
        .await?;

    tx.schema()
        .create("task_assignee", |table| {
            ente(table, "task_assignee");
            // l'audit e `undo_operation` (annullare una fusione) ritrovano la riga per `id`
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("task_id");
            table.uuid("person_id");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "task_id", "person_id"])
                .name("task_assignee_tenant_id_task_id_person_id_key");
            rif(table, "task_assignee", "task_id", "task", true);
            rif(table, "task_assignee", "person_id", "person", false);
        })
        .await?;

    tx.schema()
        .create("task_contact", |table| {
            ente(table, "task_contact");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("task_id");
            table.uuid("person_id").nullable();
            table.uuid("organization_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "task_contact", "task_id", "task", true);
            rif(table, "task_contact", "person_id", "person", false);
            rif(table, "task_contact", "organization_id", "organization", false);
            table.check(
                "task_contact_check",
                db::raw!("num_nonnulls(person_id, organization_id) = 1"),
            );
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 3), ricavato dalla coppia di colonne, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table task_contact add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table task_contact add constraint task_contact_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index task_contact_party_id on task_contact (tenant_id, party_id)")
        .statement()
        .await?;
    // un contatto, persona o organizzazione, compare una volta sola per cosa da fare
    tx.query("create unique index task_contact_person on task_contact (tenant_id, task_id, person_id) where person_id is not null")
        .statement()
        .await?;
    tx.query("create unique index task_contact_organization on task_contact (tenant_id, task_id, organization_id) where organization_id is not null")
        .statement()
        .await?;

    // lo storico dei contatti (0003) può nascere da una cosa da fare
    tx.query("alter table contact_log add foreign key (tenant_id, task_id) references task (tenant_id, id) on delete set null (task_id)")
        .statement()
        .await?;

    tx.schema()
        .create("engagement", |table| {
            ente(table, "engagement");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.uuid("section_id");
            // volontario, lavoro sportivo, occasionale, dipendente, partita IVA: le soglie sono promemoria
            table.text("classification");
            table.text("role");
            table.date("valid_from");
            table.date("valid_to").nullable();
            // `{"kind": "hourly|per_lesson|flat", "amount_cents": 2500}`
            table.jsonb("rate").nullable();
            table.uuid("letter_document_id").nullable();
            table.timestamp("letter_acknowledged_at").nullable();
            table.date("rasd_notified_on").nullable();
            table.text("note").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "engagement", "person_id", "person", false);
            rif(table, "engagement", "section_id", "section", false);
            rif(table, "engagement", "letter_document_id", "issued_document", false);
            table.index(["tenant_id", "person_id"]).name("engagement_tenant_id_person_id_idx");
            table.check("engagement_check", db::raw!("(valid_to is null) or (valid_to >= valid_from)"));
            table.check(
                "engagement_classification_check",
                db::raw!("classification in ('volunteer', 'sport_work', 'occasional', 'employee', 'vat')"),
            );
        })
        .await?;

    tx.schema()
        .create("payee_bank_account", |table| {
            ente(table, "payee_bank_account");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.binary("iban_enc");
            table.text("iban_last4");
            table.text("holder_name");
            table.date("valid_from").default(oggi());
            table.date("valid_to").nullable();
            table.uuid("entered_by_account_id").nullable();
            table.uuid("verified_by_account_id").nullable();
            table.timestamp("verified_at").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "payee_bank_account", "person_id", "person", false);
            rif(table, "payee_bank_account", "entered_by_account_id", "account", false);
            rif(table, "payee_bank_account", "verified_by_account_id", "account", false);
            table.check(
                "payee_bank_account_check",
                db::raw!("(verified_by_account_id is null) or (verified_by_account_id is distinct from entered_by_account_id)"),
            );
            table.check(
                "payee_bank_account_holder_name_check",
                db::raw!("length(trim(both from holder_name)) > 0"),
            );
        })
        .await?;
    // un solo IBAN in corso per persona
    tx.query("create unique index payee_bank_account_current on payee_bank_account (tenant_id, person_id) where (valid_to is null)")
        .statement()
        .await?;

    tx.schema()
        .create("payout_batch", |table| {
            ente(table, "payout_batch");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.date("execution_date");
            table.text("status").default("draft");
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "payout_batch", "legal_entity_id", "legal_entity", false);
            rif(table, "payout_batch", "created_by_account_id", "account", false);
            table.check(
                "payout_batch_status_check",
                db::raw!("status in ('draft', 'exported', 'paid')"),
            );
        })
        .await?;

    tx.schema()
        .create("compensation", |table| {
            ente(table, "compensation");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("engagement_id");
            table.date("period_start");
            table.date("period_end");
            // ore o lezioni dal registro
            table.decimal("units", 10, 2).nullable();
            table.big_integer("amount_cents");
            table.uuid("payout_batch_id").nullable();
            // l'IBAN usato nella distinta (cifrato, com'era quel giorno)
            table.uuid("paid_to_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "engagement_id", "period_start", "period_end"])
                .name("compensation_tenant_id_engagement_id_period_start_period_en_key");
            rif(table, "compensation", "engagement_id", "engagement", false);
            rif(table, "compensation", "payout_batch_id", "payout_batch", false);
            rif(table, "compensation", "paid_to_account_id", "payee_bank_account", false);
            rif(table, "compensation", "created_by_account_id", "account", false);
            table.check("compensation_check", db::raw!("period_end >= period_start"));
            table.check("compensation_amount_cents_check", db::raw!("amount_cents >= 0"));
        })
        .await?;

    tx.schema()
        .create("compensation_declaration", |table| {
            ente(table, "compensation_declaration");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.small_integer("year");
            // compensi per lavoro sportivo ricevuti da altri enti nell'anno, dichiarati dal collaboratore
            table.big_integer("other_entities_cents");
            table.date("declared_on").default(oggi());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "person_id", "year"])
                .name("compensation_declaration_tenant_id_person_id_year_key");
            rif(table, "compensation_declaration", "person_id", "person", false);
            table.check(
                "compensation_declaration_other_entities_cents_check",
                db::raw!("other_entities_cents >= 0"),
            );
        })
        .await?;

    tx.schema()
        .create("expense_claim", |table| {
            ente(table, "expense_claim");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.uuid("person_id");
            // `documented` (con giustificativo) o `self_certified` (autocertificato, nei limiti di legge)
            table.text("kind");
            table.text("description");
            table.big_integer("amount_cents");
            table.date("incurred_on");
            table.text("status").default("submitted");
            table.uuid("decided_by_account_id").nullable();
            table.timestamp("decided_at").nullable();
            table.text("rejection_reason").nullable();
            table.uuid("payout_batch_id").nullable();
            table.uuid("paid_to_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "expense_claim", "legal_entity_id", "legal_entity", false);
            rif(table, "expense_claim", "person_id", "person", false);
            rif(table, "expense_claim", "decided_by_account_id", "account", false);
            rif(table, "expense_claim", "payout_batch_id", "payout_batch", false);
            rif(table, "expense_claim", "paid_to_account_id", "payee_bank_account", false);
            rif(table, "expense_claim", "created_by_account_id", "account", false);
            table.check(
                "expense_claim_check",
                db::raw!("(payout_batch_id is null) or (status = 'approved')"),
            );
            table.check(
                "expense_claim_kind_check",
                db::raw!("kind in ('documented', 'self_certified')"),
            );
            table.check(
                "expense_claim_description_check",
                db::raw!("length(trim(both from description)) > 0"),
            );
            table.check("expense_claim_amount_cents_check", db::raw!("amount_cents > 0"));
            table.check(
                "expense_claim_status_check",
                db::raw!("status in ('submitted', 'approved', 'rejected')"),
            );
        })
        .await?;

    tx.schema()
        .create("insurance_policy", |table| {
            ente(table, "insurance_policy");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("insurer");
            table.text("number");
            // `volunteers`, `members`, `activities`, `third_party`
            table.jsonb("covers").default("[]");
            table.date("valid_from");
            table.date("valid_to");
            table.text("note").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "insurance_policy", "legal_entity_id", "legal_entity", false);
            table.check("insurance_policy_check", db::raw!("valid_to >= valid_from"));
            table.check(
                "insurance_policy_insurer_check",
                db::raw!("length(trim(both from insurer)) > 0"),
            );
            table.check(
                "insurance_policy_number_check",
                db::raw!("length(trim(both from number)) > 0"),
            );
            table.check(
                "insurance_policy_covers_check",
                db::raw!(
                    "(jsonb_typeof(covers) = 'array') and (covers <@ '[\"volunteers\", \"members\", \"activities\", \"third_party\"]'::jsonb)"
                ),
            );
        })
        .await?;

    tx.schema()
        .create("safeguarding_officer", |table| {
            ente(table, "safeguarding_officer");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.uuid("person_id");
            table.date("valid_from").default(oggi());
            table.date("valid_to").nullable();
            table.text("contact_email").nullable();
            // nome e recapito sulla pagina pubblica dell'ente
            table.boolean("public").default(true);
            table.primary(["tenant_id", "id"]);
            rif(table, "safeguarding_officer", "legal_entity_id", "legal_entity", false);
            rif(table, "safeguarding_officer", "person_id", "person", false);
        })
        .await?;
    // un solo responsabile in corso per ente
    tx.query("create unique index safeguarding_officer_current on safeguarding_officer (tenant_id, legal_entity_id) where (valid_to is null)")
        .statement()
        .await?;

    tx.schema()
        .create("conduct_code", |table| {
            ente(table, "conduct_code");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.integer("version");
            table.text("title");
            table.text("body");
            table.date("published_on").default(oggi());
            // dopo quanti mesi l'accettazione va rinnovata; null = vale finché non esce una nuova versione
            table.integer("renew_months").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "legal_entity_id", "version"])
                .name("conduct_code_tenant_id_legal_entity_id_version_key");
            rif(table, "conduct_code", "legal_entity_id", "legal_entity", false);
            table.check("conduct_code_renew_months_check", db::raw!("renew_months > 0"));
        })
        .await?;

    tx.schema()
        .create("conduct_acceptance", |table| {
            ente(table, "conduct_acceptance");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("conduct_code_id");
            table.uuid("person_id");
            table.timestamp("accepted_at").default(adesso());
            // `portal` (la persona o il tutore) o `paper` (registrata dalla segreteria)
            table.text("channel");
            table.uuid("recorded_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "conduct_acceptance", "conduct_code_id", "conduct_code", true);
            rif(table, "conduct_acceptance", "person_id", "person", false);
            rif(table, "conduct_acceptance", "recorded_by_account_id", "account", false);
            table
                .index(["tenant_id", "person_id", "conduct_code_id"])
                .name("conduct_acceptance_person");
            table.check(
                "conduct_acceptance_channel_check",
                db::raw!("channel in ('portal', 'paper')"),
            );
        })
        .await?;

    // Senza trigger di audit: una segnalazione anonima non deve lasciare l'account di chi scrive.
    // Le letture del responsabile si registrano a mano.
    tx.schema()
        .create("safeguarding_report", |table| {
            ente(table, "safeguarding_report");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.timestamp("submitted_at").default(adesso());
            table.uuid("reporter_person_id").nullable();
            table.binary("body_enc");
            table.text("status").default("received");
            table.uuid("handled_by_person_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "safeguarding_report", "legal_entity_id", "legal_entity", false);
            rif(table, "safeguarding_report", "reporter_person_id", "person", false);
            rif(table, "safeguarding_report", "handled_by_person_id", "person", false);
            table.check(
                "safeguarding_report_status_check",
                db::raw!("status in ('received', 'in_progress', 'closed')"),
            );
        })
        .await?;

    tx.schema()
        .create("practice_type", |table| {
            ente(table, "practice_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            // stati in ordine, il primo è quello iniziale
            table.jsonb("states");
            table.boolean("public_grant").default(false);
            table.primary(["tenant_id", "id"]);
            table.unique(["tenant_id", "code"]).name("practice_type_tenant_id_code_key");
            table.check("practice_type_code_check", codice());
            table.check("practice_type_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check(
                "practice_type_states_check",
                db::raw!("(jsonb_typeof(states) = 'array') and (states <> '[]'::jsonb)"),
            );
        })
        .await?;

    tx.schema()
        .create("practice", |table| {
            ente(table, "practice");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("practice_type_id");
            table.uuid("legal_entity_id");
            table.uuid("organization_id").nullable();
            // anagrafica unica (fase 4): in alternativa all'organizzazione
            table.uuid("person_id").nullable();
            table.text("title");
            table.text("state");
            table.big_integer("amount_cents").nullable();
            table.date("due_on").nullable();
            // l'incasso: per i contributi pubblici è quello che va in trasparenza (criterio di cassa)
            table.date("received_on").nullable();
            table.big_integer("received_cents").nullable();
            // un contributo pubblico si pubblica salvo scelta contraria
            table.boolean("published").default(true);
            table.text("note").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.timestamp("deleted_at").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "practice", "practice_type_id", "practice_type", false);
            rif(table, "practice", "legal_entity_id", "legal_entity", false);
            rif(table, "practice", "organization_id", "organization", false);
            rif(table, "practice", "person_id", "person", false);
            table.check(
                "practice_party_check",
                db::raw!("num_nonnulls(person_id, organization_id) <= 1"),
            );
            rif(table, "practice", "created_by_account_id", "account", false);
            table.check(
                "practice_check",
                db::raw!("(received_on is null) = (received_cents is null)"),
            );
            table.check("practice_title_check", db::raw!("length(trim(both from title)) > 0"));
            table.check("practice_amount_cents_check", db::raw!("amount_cents >= 0"));
            table.check("practice_received_cents_check", db::raw!("received_cents >= 0"));
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 4), ricavato da persona o organizzazione, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table practice add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table practice add constraint practice_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index practice_party_id on practice (tenant_id, party_id)")
        .statement()
        .await?;
    Ok(())
}
