//! Piattaforma: estensioni, funzioni di base, tabelle comuni a tutti gli enti (fuori dalla RLS) e
//! loro dati.
//!
//! Requisiti: PostgreSQL 18 (uuidv7) e due ruoli già creati (db/init/00-ruoli.sql):
//!   app_owner  proprietario degli oggetti, esegue le migrazioni
//!   app_user   usato dall'API e dal worker; LOGIN, senza BYPASSRLS
//!
//! Convenzioni (docs/schema-dati.md):
//!   - ogni tabella di un ente ha tenant_id, PK (tenant_id, id) e FK composite: un riferimento
//!     non può puntare a una riga di un altro ente nemmeno per errore;
//!   - RLS su tenant_id = app_tenant() (0011): senza app.tenant_id impostato non si vede nulla;
//!   - importi in centesimi (bigint), testi traducibili in jsonb {"it": "...", "en": "..."};
//!   - testi che finiscono su documenti fiscali restano in italiano e non sono traducibili.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce
//! per nome); restano SQL solo schema, estensioni, funzioni e indici parziali.
use laravel::db::{self, AnyTransaction, Raw, values};
use laravel::numeric::Decimal;
use laravel::time::civil::date;
use serde_json::json;

/// Adesso in UTC: il default degli istanti, `timestamp` senza fuso come in Laravel.
fn adesso() -> Raw {
    db::raw!("(now() at time zone 'utc')")
}

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("create extension if not exists btree_gist")
        .statement()
        .await?;
    tx.query("create extension if not exists pg_trgm")
        .statement()
        .await?;
    tx.query("create schema platform").statement().await?;
    tx.query(
        "create function app_tenant() returns uuid
            language sql stable
            as $$ select nullif(current_setting('app.tenant_id', true), '')::uuid $$",
    )
    .statement()
    .await?;
    tx.query(
        "create function i18n_ok(j jsonb) returns boolean
            language sql immutable
            as $$ select jsonb_typeof(j) = 'object' and j <> '{}'::jsonb $$",
    )
    .statement()
    .await?;

    tx.schema()
        .create("platform.tenant", |table| {
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("slug");
            table.text("name");
            table.text("status").default("active");
            table.text("default_locale").default("it");
            table.jsonb("locales").default("[\"it\"]");
            table.timestamp("created_at").default(adesso());
            table.boolean("require_staff_2fa").default(true);
            table.timestamp("dpa_accepted_at").nullable();
            table.text("dpa_version").nullable();
            table.boolean("family_signup").default(false);
            table.jsonb("hidden_modules").default("[]");
            table.primary(["id"]);
            table.unique(["slug"]).name("tenant_slug_key");
            table.check(
                "tenant_slug_check",
                db::raw!("slug ~ '^[a-z0-9]([a-z0-9-]{{0,61}}[a-z0-9])?$'"),
            );
            table.check(
                "tenant_status_check",
                db::raw!("status in ('active', 'inactive')"),
            );
            table.check(
                "tenant_locales_check",
                db::raw!("jsonb_typeof(locales) = 'array'"),
            );
            table.check(
                "tenant_hidden_modules_check",
                db::raw!("jsonb_typeof(hidden_modules) = 'array'"),
            );
            table.check(
                "tenant_check",
                db::raw!("locales @> jsonb_build_array(default_locale)"),
            );
        })
        .await?;

    // I webhook di Stripe Connect arrivano prima di sapere l'ente: si risale da qui.
    // La chiave esterna verso legal_entity arriva con la tabella (0002).
    tx.schema()
        .create("platform.stripe_account", |table| {
            table.text("account_id");
            table.uuid("tenant_id");
            table.uuid("legal_entity_id");
            table.boolean("charges_enabled").default(false);
            table.timestamp("updated_at").default(adesso());
            table.primary(["account_id"]);
            table
                .unique(["tenant_id", "legal_entity_id"])
                .name("stripe_account_tenant_id_legal_entity_id_key");
        })
        .await?;

    tx.schema()
        .create("platform.webhook_event", |table| {
            table.text("provider");
            table.text("event_id");
            table.timestamp("received_at").default(adesso());
            table.timestamp("processed_at").nullable();
            table.primary(["provider", "event_id"]);
        })
        .await?;

    // Chiave dati dell'ente, cifrata con la chiave della piattaforma (MASTER_KEY, solo nell'ambiente
    // dell'applicazione): una copia del database da sola non basta a leggere i segreti degli enti.
    tx.schema()
        .create("platform.tenant_key", |table| {
            table.uuid("tenant_id");
            table.integer("version");
            table.binary("wrapped_key");
            table.boolean("active").default(true);
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "version"]);
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .name("tenant_key_tenant_id_fkey");
        })
        .await?;
    tx.query("create unique index tenant_key_active on platform.tenant_key (tenant_id) where active")
        .statement()
        .await?;

    // Fuori dalla RLS come platform.tenant: serve a risolvere l'ente prima di conoscerlo. L'API
    // filtra sempre per tenant_id. I sottodomini della piattaforma non stanno qui: vengono dallo slug.
    tx.schema()
        .create("platform.tenant_domain", |table| {
            table.text("host");
            table.uuid("tenant_id");
            table.text("kind").default("custom");
            table.text("status").default("pending");
            table.text("verification_token");
            table.timestamp("verified_at").nullable();
            table.timestamp("last_checked_at").nullable();
            table.boolean("is_primary").default(false);
            table.jsonb("landing").nullable();
            table.boolean("allow_backoffice").default(false);
            table.text("default_locale").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["host"]);
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .name("tenant_domain_tenant_id_fkey");
            table.check(
                "tenant_domain_host_check",
                db::raw!(
                    "host = lower(host) and host ~ '^([a-z0-9]([a-z0-9-]{{0,61}}[a-z0-9])?\\.)+[a-z0-9-]{{2,63}}$'"
                ),
            );
            table.check(
                "tenant_domain_kind_check",
                db::raw!("kind in ('platform', 'custom')"),
            );
            table.check(
                "tenant_domain_status_check",
                db::raw!("status in ('pending', 'active', 'failed', 'disabled')"),
            );
            table.index(["tenant_id"]).name("tenant_domain_tenant");
        })
        .await?;
    tx.query(
        "create unique index tenant_domain_primary on platform.tenant_domain (tenant_id) where is_primary",
    )
    .statement()
    .await?;

    // ── Catalogo delle forme giuridiche, uguale per tutti gli enti ──
    tx.schema()
        .create("platform.legal_form", |table| {
            table.text("code");
            table.jsonb("name_i18n");
            table.boolean("has_members");
            table.boolean("has_governance");
            table.boolean("can_be_ets");
            table.jsonb("defaults").default("{}");
            table.primary(["code"]);
            table.check("legal_form_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
        })
        .await?;

    // Accesso in corso (10 minuti, una volta sola): fuori dalla RLS perché il ritorno dal fornitore
    // arriva sull'indirizzo della piattaforma, prima di sapere quale ente.
    tx.schema()
        .create("platform.sso_state", |table| {
            table.binary("state_hash");
            table.uuid("tenant_id");
            table.text("provider");
            table.text("nonce");
            table.text("code_verifier");
            table.text("return_origin");
            table.text("next_path").default("/");
            table
                .timestamp("expires_at")
                .default(db::raw!("((now() at time zone 'utc') + '00:10:00'::interval)"));
            table.primary(["state_hash"]);
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .cascade_on_delete()
                .name("sso_state_tenant_id_fkey");
        })
        .await?;

    tx.schema()
        .create("platform.revenue_nature", |table| {
            table.text("code");
            table.jsonb("name_i18n");
            table.text("treatment");
            table.text("receipt_wording").nullable();
            table.small_integer("sort").default(0);
            table.primary(["code"]);
            table.check("revenue_nature_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check(
                "revenue_nature_treatment_check",
                db::raw!("treatment in ('institutional', 'commercial', 'exempt', 'excluded')"),
            );
        })
        .await?;

    tx.schema()
        .create("platform.tax_rule", |table| {
            table.text("code");
            table.jsonb("name_i18n");
            table.text("legal_ref");
            table.decimal("percent", 5, 2);
            table.big_integer("cap_cents").nullable();
            table.small_integer("min_age").nullable();
            table.small_integer("max_age").nullable();
            table.jsonb("requires_registration").default("[]");
            table.text("wording");
            table.date("valid_from");
            table.date("valid_to").nullable();
            table.primary(["code"]);
            table.check("tax_rule_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check(
                "tax_rule_requires_registration_check",
                db::raw!("jsonb_typeof(requires_registration) = 'array'"),
            );
        })
        .await?;

    tx.schema()
        .create("platform.email_suppression", |table| {
            table.text("email");
            table.text("kind");
            table.text("reason").nullable();
            table.integer("soft_count").default(0);
            table.boolean("suppressed").default(false);
            table.timestamp("updated_at").default(adesso());
            table.primary(["email"]);
            table.check("email_suppression_email_check", db::raw!("email = lower(email)"));
            table.check(
                "email_suppression_kind_check",
                db::raw!("kind in ('permanent', 'temporary', 'complaint')"),
            );
        })
        .await?;

    tx.schema()
        .create("platform.operator", |table| {
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("email");
            table.text("name");
            table.text("password_hash");
            table.boolean("active").default(true);
            table.timestamp("created_at").default(adesso());
            table.primary(["id"]);
            table.unique(["email"]).name("operator_email_key");
            table.check("operator_email_check", db::raw!("email = lower(email)"));
        })
        .await?;

    tx.schema()
        .create("platform.operator_session", |table| {
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("operator_id");
            table.binary("token_hash");
            table.timestamp("expires_at");
            table.timestamp("created_at").default(adesso());
            table.primary(["id"]);
            table
                .foreign(["operator_id"])
                .references("platform.operator", ["id"])
                .name("operator_session_operator_id_fkey");
            table
                .unique(["token_hash"])
                .name("operator_session_token_hash_key");
        })
        .await?;

    tx.schema()
        .create("platform.support_access", |table| {
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("tenant_id");
            table.uuid("operator_id");
            table.uuid("account_id");
            table.text("reason");
            table.binary("handoff_hash").nullable();
            table.timestamp("started_at").default(adesso());
            table.timestamp("ends_at");
            table.timestamp("claimed_at").nullable();
            table.primary(["id"]);
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .name("support_access_tenant_id_fkey");
            table
                .foreign(["operator_id"])
                .references("platform.operator", ["id"])
                .name("support_access_operator_id_fkey");
            table
                .unique(["handoff_hash"])
                .name("support_access_handoff_hash_key");
            table.check(
                "support_access_reason_check",
                db::raw!("length(trim(both from reason)) >= 10"),
            );
        })
        .await?;
    tx.query(
        "create index support_access_tenant on platform.support_access (tenant_id, started_at desc)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("platform.access_recovery", |table| {
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("tenant_id");
            table.uuid("operator_id");
            table.text("representative_name");
            table.text("representative_tax_code");
            table.boolean("document_checked");
            table.text("minutes");
            table.text("new_admin_first_name");
            table.text("new_admin_last_name");
            table.text("new_admin_email");
            table.timestamp("opened_at").default(adesso());
            table.timestamp("wait_until");
            table.integer("notified").default(0);
            table.binary("objection_hash");
            table.timestamp("objected_at").nullable();
            table.timestamp("completed_at").nullable();
            table.uuid("completed_by_operator_id").nullable();
            table.primary(["id"]);
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .name("access_recovery_tenant_id_fkey");
            table
                .foreign(["operator_id"])
                .references("platform.operator", ["id"])
                .name("access_recovery_operator_id_fkey");
            table
                .foreign(["completed_by_operator_id"])
                .references("platform.operator", ["id"])
                .name("access_recovery_completed_by_operator_id_fkey");
            table
                .unique(["objection_hash"])
                .name("access_recovery_objection_hash_key");
            table.check(
                "access_recovery_document_checked_check",
                db::raw!("document_checked"),
            );
            table.check(
                "access_recovery_minutes_check",
                db::raw!("length(trim(both from minutes)) >= 20"),
            );
            table.check(
                "access_recovery_new_admin_email_check",
                db::raw!("new_admin_email = lower(new_admin_email)"),
            );
        })
        .await?;
    tx.query(
        "create index access_recovery_tenant on platform.access_recovery (tenant_id, opened_at desc)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("platform.network", |table| {
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("owner_tenant_id");
            table.text("name");
            table.timestamp("created_at").default(adesso());
            table.primary(["id"]);
            table
                .foreign(["owner_tenant_id"])
                .references("platform.tenant", ["id"])
                .name("network_owner_tenant_id_fkey");
            table
                .unique(["owner_tenant_id"])
                .name("network_owner_tenant_id_key");
            table.check(
                "network_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
        })
        .await?;

    tx.schema()
        .create("platform.network_member", |table| {
            table.uuid("network_id");
            table.uuid("tenant_id");
            table.text("status").default("invited");
            table.jsonb("shares").default("[]");
            table.timestamp("invited_at").default(adesso());
            table.timestamp("joined_at").nullable();
            table.timestamp("changed_at").default(adesso());
            table.primary(["network_id", "tenant_id"]);
            table
                .foreign(["network_id"])
                .references("platform.network", ["id"])
                .cascade_on_delete()
                .name("network_member_network_id_fkey");
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .name("network_member_tenant_id_fkey");
            table.check(
                "network_member_status_check",
                db::raw!("status in ('invited', 'active', 'left')"),
            );
            table.check(
                "network_member_shares_check",
                db::raw!(
                    "jsonb_typeof(shares) = 'array' and shares <@ '[\"members\", \"enrollments\", \"revenue\"]'::jsonb"
                ),
            );
        })
        .await?;

    // Limiti di frequenza per IP (fra gli altri prenotazioni, recupero della password, link di
    // accesso): un contatore per finestra, condiviso fra le istanze dell'API. Il worker toglie i
    // contatori vecchi.
    tx.schema()
        .create("platform.rate_limit", |table| {
            table.text("key");
            table.timestamp("window_started_at");
            table.integer("hits");
            table.primary(["key"]);
        })
        .await?;

    // Ogni tentativo fallito (password o codice della verifica in due passaggi) lascia una riga
    // anche nella piattaforma, senza l'email (solo un'impronta per contare gli account diversi) e
    // senza RLS, così la console vede gli attacchi che attraversano gli enti. I tentativi dell'ente
    // si cancellano dopo un accesso riuscito; queste righe restano 30 giorni (le toglie il worker).
    tx.schema()
        .create("platform.login_failure", |table| {
            table.timestamp("at").default(adesso());
            table.uuid("tenant_id");
            table.text("email_hash");
            table.text("ip").nullable();
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .name("login_failure_tenant_id_fkey");
            table.index(["at"]).name("login_failure_at");
        })
        .await?;

    tx.query(
        "create function app_setting_uuid(name text) returns uuid
            language sql stable
            as $$ select nullif(current_setting(name, true), '')::uuid $$",
    )
    .statement()
    .await?;
    tx.query(
        "create function app_ip() returns text
            language sql stable
            as $$ select nullif(current_setting('app.ip', true), '') $$",
    )
    .statement()
    .await?;
    // Il corpo resta a sinistra: PostgreSQL conserva il testo così com'è.
    tx.query(
        "create function login_failure_copy() returns trigger
    language plpgsql
    as $$
begin
    insert into platform.login_failure (at, tenant_id, email_hash, ip)
    values (new.at, new.tenant_id, left(encode(sha256(convert_to(new.email, 'UTF8')), 'hex'), 16), new.ip);
    return new;
end $$",
    )
    .statement()
    .await?;

    dati().await
}

/// I dati di riferimento della piattaforma, uguali per tutti gli enti.
async fn dati() -> laravel::Result<()> {
    let forma = |code: &str, en: &str, it: &str, members: bool, governance: bool, ets: bool| {
        values! {
            code: code.to_owned(),
            name_i18n: json!({"en": en, "it": it}),
            has_members: members,
            has_governance: governance,
            can_be_ets: ets,
        }
    };
    db::table("platform.legal_form")
        .insert([
            forma("aps", "Social promotion association", "Associazione di promozione sociale", true, true, true),
            forma("asd", "Amateur sports association", "Associazione sportiva dilettantistica", true, true, true),
            forma("ecclesiastical", "Church body", "Ente ecclesiastico", false, false, true),
            forma("ets", "Other third-sector body", "Altro ente del Terzo settore", true, true, true),
            forma("odv", "Voluntary organisation", "Organizzazione di volontariato", true, true, true),
            forma("other", "Other", "Altra forma", true, true, false),
            forma("ssd", "Amateur sports company", "Società sportiva dilettantistica", true, true, false),
        ])
        .await?;

    let natura = |code: &str, en: &str, it: &str, treatment: &str, sort: i16| {
        values! {
            code: code.to_owned(),
            name_i18n: json!({"en": en, "it": it}),
            treatment: treatment.to_owned(),
            sort: sort,
        }
    };
    db::table("platform.revenue_nature")
        .insert([
            natura("donation", "Donation", "Erogazione liberale", "excluded", 3),
            natura("five_per_thousand", "5 per thousand", "5 per mille", "excluded", 5),
            natura("fundraising", "Fundraising", "Raccolta fondi", "excluded", 6),
            natura("membership_fee", "Membership fee", "Quota associativa", "institutional", 1),
            natura("other_activities", "Other activities", "Attività diverse", "commercial", 7),
            natura("public_contribution", "Public contribution", "Contributo pubblico", "excluded", 4),
            natura("reimbursement", "Expense reimbursement", "Rimborso spese", "excluded", 8),
            natura("security_deposit", "Security deposit", "Deposito cauzionale", "excluded", 9),
            natura("specific_consideration", "Specific consideration", "Corrispettivo specifico", "institutional", 2),
        ])
        .await?;

    let percento = |p: &str| p.parse::<Decimal>().expect("percentuale valida");
    db::table("platform.tax_rule")
        .insert([
            values! {
                code: "donation_asd",
                name_i18n: json!({"en": "Donation to an amateur sports club", "it": "Erogazione liberale a un'ASD"}),
                legal_ref: "art. 15, comma 1, lettera i-ter, TUIR",
                percent: percento("19.00"),
                cap_cents: Some(150000_i64),
                min_age: None::<i16>,
                max_age: None::<i16>,
                requires_registration: json!(["sport_registry"]),
                wording: "Erogazione liberale in denaro di {beneficiary}, versata con mezzo tracciabile a un'associazione sportiva dilettantistica: detraibile ai sensi dell'art. 15, comma 1, lettera i-ter, del TUIR.",
                valid_from: date(2003, 1, 1),
            },
            values! {
                code: "donation_ets",
                name_i18n: json!({"en": "Donation to a third-sector body", "it": "Erogazione liberale a un ETS"}),
                legal_ref: "art. 83, D.Lgs. 117/2017",
                percent: percento("30.00"),
                cap_cents: Some(3000000_i64),
                min_age: None::<i16>,
                max_age: None::<i16>,
                requires_registration: json!(["runts"]),
                wording: "Erogazione liberale in denaro di {beneficiary}, versata con mezzo tracciabile a un ente del Terzo settore iscritto al RUNTS: detraibile ai sensi dell'art. 83, comma 1, del D.Lgs. 117/2017 o, in alternativa, deducibile nei limiti del comma 2.",
                valid_from: date(2018, 1, 1),
            },
            values! {
                code: "music_e_quater",
                name_i18n: json!({"en": "Children's music lessons", "it": "Studio della musica dei ragazzi"}),
                legal_ref: "art. 15, comma 1, lettera e-quater, TUIR",
                percent: percento("19.00"),
                cap_cents: Some(100000_i64),
                min_age: Some(5_i16),
                max_age: Some(18_i16),
                requires_registration: json!(["regional_music_schools", "pa_recognition"]),
                wording: "Spesa sostenuta per l'iscrizione e l'abbonamento di {beneficiary}, nato/a il {birth_date}, a scuola di musica iscritta nei registri regionali o riconosciuta da una pubblica amministrazione, detraibile ai sensi dell'art. 15, comma 1, lettera e-quater, del TUIR.",
                valid_from: date(2021, 1, 1),
            },
            values! {
                code: "sport_i_quinquies",
                name_i18n: json!({"en": "Children's sport", "it": "Attività sportiva dei ragazzi"}),
                legal_ref: "art. 15, comma 1, lettera i-quinquies, TUIR",
                percent: percento("19.00"),
                cap_cents: Some(21000_i64),
                min_age: Some(5_i16),
                max_age: Some(18_i16),
                requires_registration: json!(["sport_registry"]),
                wording: "Spesa sostenuta per la pratica sportiva dilettantistica di {beneficiary}, nato/a il {birth_date}, detraibile ai sensi dell'art. 15, comma 1, lettera i-quinquies, del TUIR.",
                valid_from: date(2007, 1, 1),
            },
        ])
        .await?;
    Ok(())
}
