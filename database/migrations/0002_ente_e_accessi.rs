//! Ente, sezioni, account e credenziali, ruoli e permessi, identità visiva, configurazione.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce
//! per nome); restano SQL solo gli indici parziali o su espressione, `nulls not distinct`,
//! l'identità di `audit_log` e il trigger dei tentativi falliti.
use laravel::db::schema::Blueprint;
use laravel::db::{self, AnyTransaction, Raw};

/// Adesso in UTC: il default degli istanti, `timestamp` senza fuso come in Laravel.
fn adesso() -> Raw {
    db::raw!("(now() at time zone 'utc')")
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

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("legal_entity", |table| {
            ente(table, "legal_entity");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            table.text("tax_code");
            table.text("vat_number").nullable();
            table.text("address").nullable();
            table.small_integer("fiscal_year_start_month").default(1);
            table.timestamp("created_at").default(adesso());
            // ── Entità giuridiche: codice stabile e forma dal catalogo ──
            table.text("code");
            table.text("legal_form");
            // ramo ETS di un ente ecclesiastico
            table.boolean("ets_branch").default(false);
            table.jsonb("dunning_policy").nullable();
            table.text("stamp_duty").default("exempt");
            table.text("stamp_duty_text").nullable();
            table.small_integer("credit_validity_months").nullable();
            table.text("sepa_iban").nullable();
            // lo statuto ammette come soci altri enti (art. 35 c. 3 CTS); il limite resta alla segreteria
            table.boolean("admits_entity_members").default(false);
            // come pagare (IBAN e causale, contanti in segreteria…), nel riepilogo che arriva all'iscrizione
            table.text("payment_instructions").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "tax_code"])
                .name("legal_entity_tenant_id_tax_code_key");
            table.unique(["tenant_id", "code"]).name("legal_entity_code");
            table
                .foreign(["legal_form"])
                .references("platform.legal_form", ["code"])
                .name("legal_entity_legal_form_fkey");
            table.check(
                "legal_entity_tax_code_check",
                db::raw!("tax_code ~ '^[0-9]{{11}}$'"),
            );
            table.check(
                "legal_entity_vat_number_check",
                db::raw!("vat_number ~ '^[0-9]{{11}}$'"),
            );
            table.check(
                "legal_entity_fiscal_year_start_month_check",
                db::raw!("fiscal_year_start_month >= 1 and fiscal_year_start_month <= 12"),
            );
            table.check(
                "legal_entity_code_format",
                db::raw!("code ~ '^[a-z0-9][a-z0-9_-]*$'"),
            );
            table.check(
                "legal_entity_stamp_duty_check",
                db::raw!("stamp_duty in ('exempt', 'virtual', 'physical')"),
            );
            table.check(
                "legal_entity_credit_validity_months_check",
                db::raw!("credit_validity_months > 0"),
            );
            table.check(
                "legal_entity_sepa_iban_check",
                db::raw!("sepa_iban ~ '^[A-Z]{{2}}[0-9]{{2}}[A-Z0-9]{{11,30}}$'"),
            );
            table.check(
                "legal_entity_payment_instructions_check",
                db::raw!("length(payment_instructions) <= 2000"),
            );
            table.check(
                "legal_entity_stamp_duty_text",
                db::raw!("stamp_duty <> 'virtual' or stamp_duty_text is not null"),
            );
        })
        .await?;
    tx.schema()
        .alter("platform.stripe_account", |table| {
            table
                .foreign(["tenant_id", "legal_entity_id"])
                .references("legal_entity", ["tenant_id", "id"])
                .name("stripe_account_tenant_id_legal_entity_id_fkey");
        })
        .await?;

    // ── Iscrizioni a registri e riconoscimenti (prima numeri su legal_entity) ──
    tx.schema()
        .create("legal_entity_registration", |table| {
            ente(table, "legal_entity_registration");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("registry");
            table.text("number");
            table.date("since").nullable();
            table.date("until").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "legal_entity_id"])
                .references("legal_entity", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("legal_entity_registration_tenant_id_legal_entity_id_fkey");
            table.check(
                "legal_entity_registration_registry_check",
                db::raw!("registry ~ '^[a-z][a-z0-9_]*$'"),
            );
            table.check(
                "legal_entity_registration_check",
                db::raw!("until is null or since is null or until >= since"),
            );
        })
        .await?;

    // ── Tipi di unità (sezione sportiva, scuola di musica, oratorio…) ──
    tx.schema()
        .create("unit_type", |table| {
            ente(table, "unit_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.jsonb("modules").default("[]");
            table.jsonb("defaults").default("{}");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("unit_type_tenant_id_code_key");
            table.check(
                "unit_type_code_check",
                db::raw!("code ~ '^[a-z0-9][a-z0-9_-]*$'"),
            );
            table.check("unit_type_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check(
                "unit_type_modules_check",
                db::raw!("jsonb_typeof(modules) = 'array'"),
            );
        })
        .await?;

    tx.schema()
        .create("section", |table| {
            ente(table, "section");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("code");
            table.jsonb("name_i18n");
            table.boolean("active").default(true);
            table.uuid("unit_type_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("section_tenant_id_code_key");
            table
                .foreign(["tenant_id", "legal_entity_id"])
                .references("legal_entity", ["tenant_id", "id"])
                .name("section_tenant_id_legal_entity_id_fkey");
            table
                .foreign(["tenant_id", "unit_type_id"])
                .references("unit_type", ["tenant_id", "id"])
                .name("section_tenant_id_unit_type_id_fkey");
            table.check(
                "section_code_format",
                db::raw!("code ~ '^[a-z0-9][a-z0-9_-]*$'"),
            );
            table.check("section_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
        })
        .await?;

    tx.schema()
        .create("season", |table| {
            ente(table, "season");
            table.uuid("id").default(db::raw!("uuidv7()"));
            // es. '2026/27'
            table.text("code");
            table.date("starts_on");
            table.date("ends_on");
            table.text("status").default("draft");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("season_tenant_id_code_key");
            table.check("season_check", db::raw!("ends_on > starts_on"));
            table.check(
                "season_status_check",
                db::raw!("status in ('draft', 'open', 'closed')"),
            );
        })
        .await?;

    // Account sempre per ente (docs/analisi-funzionale.md §13.3): la stessa email in due enti
    // sono due account. Ogni account è una persona dell'ente.
    tx.schema()
        .create("account", |table| {
            ente(table, "account");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.text("email");
            // null finché l'invito non è accettato o con solo magic link
            table.text("password_hash").nullable();
            table.binary("totp_secret_enc").nullable();
            table.text("locale").nullable();
            table.text("status").default("invited");
            table.timestamp("email_verified_at").nullable();
            table.timestamp("created_at").default(adesso());
            table.timestamp("last_login_at").nullable();
            table.timestamp("totp_enabled_at").nullable();
            // ultimo intervallo di 30 secondi usato: lo stesso codice non vale due volte
            table.big_integer("totp_last_step").nullable();
            // Widget della home scelti dall'account; null = il predefinito per il suo ruolo
            // (lezioni per chi insegna, da fare per la segreteria).
            table.jsonb("home_widgets").nullable();
            // Centro notifiche: le comunicazioni ricevute si rileggono nell'app; il segno dice fin
            // dove le ha già viste chi accede.
            table.timestamp("notifications_seen_at").nullable();
            // "ricordami" della guardia di sessione di Laravel (non usato: le sessioni durano già 30 giorni)
            table.text("remember_token").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "person_id"])
                .name("account_tenant_id_person_id_key");
            table.check(
                "account_status_check",
                db::raw!("status in ('invited', 'active', 'disabled')"),
            );
            table.check(
                "account_home_widgets_check",
                db::raw!("jsonb_typeof(home_widgets) = 'array'"),
            );
        })
        .await?;
    // un'email per ente, senza distinguere maiuscole e minuscole
    tx.query("create unique index account_email on account (tenant_id, lower(email))")
        .statement()
        .await?;

    // Token monouso legato a un account: nel database solo l'hash, come per le sessioni.
    tx.schema()
        .create("auth_token", |table| {
            ente(table, "auth_token");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("account_id");
            table.text("purpose");
            table.binary("token_hash");
            table.timestamp("created_at").default(adesso());
            table.timestamp("expires_at");
            table.timestamp("used_at").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["token_hash"])
                .name("auth_token_token_hash_key");
            table
                .foreign(["tenant_id", "account_id"])
                .references("account", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("auth_token_tenant_id_account_id_fkey");
            table.check(
                "auth_token_purpose_check",
                db::raw!(
                    "purpose in ('password_reset', 'magic_link', 'invite', 'login_2fa', 'handoff')"
                ),
            );
        })
        .await?;
    tx.query(
        "create index auth_token_account on auth_token (tenant_id, account_id, purpose) where used_at is null",
    )
    .statement()
    .await?;

    // Tentativi di accesso falliti, per email: oltre una soglia l'accesso si sospende per qualche minuto.
    tx.schema()
        .create("login_attempt", |table| {
            ente(table, "login_attempt");
            // minuscolo
            table.text("email");
            table.timestamp("at").default(adesso());
            table.text("ip").nullable().default(db::raw!("app_ip()"));
            table
                .index(["tenant_id", "email", "at"])
                .name("login_attempt_email");
        })
        .await?;
    // ogni tentativo fallito resta anche nella piattaforma (platform.login_failure, 0001)
    tx.query(
        "create trigger login_failure_copy
            after insert
            on login_attempt
            for each row
            execute function login_failure_copy()",
    )
    .statement()
    .await?;

    tx.schema()
        .create("recovery_code", |table| {
            ente(table, "recovery_code");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("account_id");
            table.binary("code_hash");
            table.timestamp("used_at").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "account_id"])
                .references("account", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("recovery_code_tenant_id_account_id_fkey");
        })
        .await?;
    tx.query(
        "create index recovery_code_account on recovery_code (tenant_id, account_id) where used_at is null",
    )
    .statement()
    .await?;

    // La credenziale serializzata da webauthn-rs (identificativo, chiave pubblica, contatore):
    // nessun segreto, solo la parte pubblica.
    tx.schema()
        .create("account_passkey", |table| {
            ente(table, "account_passkey");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("account_id");
            table.binary("credential_id");
            table.jsonb("credential");
            table.text("name");
            table.timestamp("created_at").default(adesso());
            table.timestamp("last_used_at").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "credential_id"])
                .name("account_passkey_tenant_id_credential_id_key");
            table
                .foreign(["tenant_id", "account_id"])
                .references("account", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("account_passkey_tenant_id_account_id_fkey");
            table.check(
                "account_passkey_name_check",
                db::raw!("length(name) >= 1 and length(name) <= 60"),
            );
            table
                .index(["tenant_id", "account_id"])
                .name("account_passkey_account");
        })
        .await?;

    // Stato di una cerimonia WebAuthn in corso (registrazione o accesso), valido 5 minuti: la
    // sfida resta sul server e vale una volta sola.
    tx.schema()
        .create("webauthn_challenge", |table| {
            ente(table, "webauthn_challenge");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("account_id").nullable();
            table.text("purpose");
            table.jsonb("state");
            table
                .timestamp("expires_at")
                .default(db::raw!("((now() at time zone 'utc') + '00:05:00'::interval)"));
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "account_id"])
                .references("account", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("webauthn_challenge_tenant_id_account_id_fkey");
            table.check(
                "webauthn_challenge_purpose_check",
                db::raw!("purpose in ('register', 'login')"),
            );
        })
        .await?;

    // Identità esterne collegate a un account: un'identità vale solo nell'ente in cui è collegata.
    tx.schema()
        .create("account_identity", |table| {
            ente(table, "account_identity");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("account_id");
            table.text("provider");
            table.text("subject");
            table.text("email").nullable();
            table.timestamp("linked_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "provider", "subject"])
                .name("account_identity_tenant_id_provider_subject_key");
            table
                .foreign(["tenant_id", "account_id"])
                .references("account", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("account_identity_tenant_id_account_id_fkey");
            table.check(
                "account_identity_provider_check",
                db::raw!("provider in ('google', 'microsoft', 'dev')"),
            );
        })
        .await?;

    tx.schema()
        .create("role", |table| {
            ente(table, "role");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("key");
            table.jsonb("name_i18n");
            table.boolean("is_system").default(false);
            table.text("reach").default("all");
            table.primary(["tenant_id", "id"]);
            table.unique(["tenant_id", "key"]).name("role_tenant_id_key_key");
            table.check("role_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check(
                "role_reach_check",
                db::raw!("reach in ('all', 'section', 'group', 'own')"),
            );
        })
        .await?;

    tx.schema()
        .create("role_permission", |table| {
            ente(table, "role_permission");
            table.uuid("role_id");
            // i permessi sono definiti nel codice (es. 'enrollment.write')
            table.text("permission");
            table.primary(["tenant_id", "role_id", "permission"]);
            table
                .foreign(["tenant_id", "role_id"])
                .references("role", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("role_permission_tenant_id_role_id_fkey");
            table.check(
                "role_permission_permission_check",
                db::raw!("permission ~ '^[a-z_]+\\.[a-z_]+$'"),
            );
        })
        .await?;

    // Ambito: tutte le colonne di ambito null = intero ente; altrimenti una sola valorizzata.
    tx.schema()
        .create("role_assignment", |table| {
            ente(table, "role_assignment");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("account_id");
            table.uuid("role_id");
            table.uuid("legal_entity_id").nullable();
            table.uuid("section_id").nullable();
            table.uuid("offer_id").nullable();
            table
                .date("valid_from")
                .default(db::raw!("((now() at time zone 'Europe/Rome')::date)"));
            table.date("valid_to").nullable();
            // Perché c'è l'assegnazione, per esempio "sostituisce il tesoriere durante le ferie".
            table.text("note").nullable();
            table.uuid("office_id").nullable();
            table.uuid("standing_group_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "account_id"])
                .references("account", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("role_assignment_tenant_id_account_id_fkey");
            table
                .foreign(["tenant_id", "role_id"])
                .references("role", ["tenant_id", "id"])
                .name("role_assignment_tenant_id_role_id_fkey");
            table
                .foreign(["tenant_id", "legal_entity_id"])
                .references("legal_entity", ["tenant_id", "id"])
                .name("role_assignment_tenant_id_legal_entity_id_fkey");
            table
                .foreign(["tenant_id", "section_id"])
                .references("section", ["tenant_id", "id"])
                .name("role_assignment_tenant_id_section_id_fkey");
            table.check(
                "role_assignment_dates",
                db::raw!("valid_to is null or valid_to >= valid_from"),
            );
            table.check(
                "role_assignment_check",
                db::raw!("num_nonnulls(legal_entity_id, section_id, offer_id, standing_group_id) <= 1"),
            );
            table
                .index(["tenant_id", "account_id"])
                .name("role_assignment_account");
        })
        .await?;
    tx.query(
        "create index role_assignment_tenant_id_office_id_idx on role_assignment (tenant_id, office_id)
            where office_id is not null",
    )
    .statement()
    .await?;

    tx.schema()
        .create("api_key", |table| {
            ente(table, "api_key");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            table.text("prefix");
            table.binary("token_hash");
            table.jsonb("scopes");
            table.uuid("created_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.timestamp("last_used_at").nullable();
            table.timestamp("revoked_at").nullable();
            // Limite di frequenza della chiave (F14): una finestra di un minuto per chiave, contata
            // nello stesso aggiornamento dell'ultimo uso.
            table.timestamp("window_started_at").nullable();
            table.integer("window_count").default(0);
            table.primary(["tenant_id", "id"]);
            table.unique(["token_hash"]).name("api_key_token_hash_key");
            table
                .foreign(["tenant_id", "created_by_account_id"])
                .references("account", ["tenant_id", "id"])
                .name("api_key_tenant_id_created_by_account_id_fkey");
            table.check(
                "api_key_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
            table.check(
                "api_key_scopes_check",
                db::raw!(
                    "jsonb_typeof(scopes) = 'array' and scopes <> '[]'::jsonb
                        and scopes <@ '[\"enrollments.read\", \"offers.read\"]'::jsonb"
                ),
            );
        })
        .await?;

    // Server MCP con OAuth 2.1 (backend/src/oauth.rs, mcp.rs): i client si registrano da soli
    // (RFC 7591), l'account li autorizza con uno scope e riceve token legati all'autorizzazione.
    // Dei token si tiene solo l'hash.
    tx.schema()
        .create("oauth_client", |table| {
            ente(table, "oauth_client");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("client_id");
            table.text("client_name");
            table.jsonb("redirect_uris");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["client_id"])
                .name("oauth_client_client_id_key");
            table.check(
                "oauth_client_client_name_check",
                db::raw!("length(trim(both from client_name)) > 0"),
            );
            table.check(
                "oauth_client_redirect_uris_check",
                db::raw!(
                    "case when jsonb_typeof(redirect_uris) = 'array'
                        then jsonb_array_length(redirect_uris) between 1 and 10 else false end"
                ),
            );
        })
        .await?;

    tx.schema()
        .create("oauth_grant", |table| {
            ente(table, "oauth_grant");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("client_id");
            table.uuid("account_id");
            table.text("scope");
            table.timestamp("created_at").default(adesso());
            table.timestamp("last_used_at").nullable();
            table.timestamp("revoked_at").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "client_id"])
                .references("oauth_client", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("oauth_grant_tenant_id_client_id_fkey");
            table
                .foreign(["tenant_id", "account_id"])
                .references("account", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("oauth_grant_tenant_id_account_id_fkey");
            table.check(
                "oauth_grant_scope_check",
                db::raw!("scope in ('read', 'write')"),
            );
        })
        .await?;

    // Codici di autorizzazione, token di accesso e di aggiornamento.
    tx.schema()
        .create("oauth_token", |table| {
            ente(table, "oauth_token");
            table.binary("token_hash");
            table.uuid("grant_id");
            table.text("kind");
            table.text("code_challenge").nullable();
            table.text("redirect_uri").nullable();
            table.timestamp("expires_at");
            table.timestamp("used_at").nullable();
            table.primary(["tenant_id", "token_hash"]);
            table
                .unique(["token_hash"])
                .name("oauth_token_token_hash_key");
            table
                .foreign(["tenant_id", "grant_id"])
                .references("oauth_grant", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("oauth_token_tenant_id_grant_id_fkey");
            table.check(
                "oauth_token_kind_check",
                db::raw!("kind in ('code', 'access', 'refresh')"),
            );
            table.check(
                "oauth_token_check",
                db::raw!(
                    "(kind = 'code') = (code_challenge is not null and redirect_uri is not null)"
                ),
            );
            table
                .index(["tenant_id", "grant_id"])
                .name("oauth_token_grant");
        })
        .await?;

    // Le chiavi esterne verso brand_asset arrivano con la tabella, più sotto.
    tx.schema()
        .create("branding", |table| {
            ente(table, "branding");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("logo_sha256").nullable();
            table.text("primary_color").default("#1f1d1a");
            table.text("secondary_color").default("#6b655c");
            table.timestamp("updated_at").default(adesso());
            table.text("president_signature_sha256").nullable();
            table.text("secretary_signature_sha256").nullable();
            table.primary(["tenant_id", "legal_entity_id"]);
            table.unique(["id"]).name("branding_id_key");
            table
                .foreign(["tenant_id", "legal_entity_id"])
                .references("legal_entity", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("branding_tenant_id_legal_entity_id_fkey");
            table.check(
                "branding_primary_color_check",
                db::raw!("primary_color ~ '^#[0-9a-f]{{6}}$'"),
            );
            table.check(
                "branding_secondary_color_check",
                db::raw!("secondary_color ~ '^#[0-9a-f]{{6}}$'"),
            );
        })
        .await?;

    // Immagini per impronta SHA-256: non cambiano mai, così un documento emesso che nomina un logo
    // lo ritrova identico anche dopo un cambio di logo, senza ricopiarlo nei suoi dati.
    tx.schema()
        .create("brand_asset", |table| {
            ente(table, "brand_asset");
            table.text("sha256");
            table.text("content_type");
            // file cifrato sul disco di Laravel (files.rs), al massimo 512 KB
            table.text("path");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "sha256"]);
            table.check(
                "brand_asset_sha256_check",
                db::raw!("sha256 ~ '^[0-9a-f]{{64}}$'"),
            );
            table.check(
                "brand_asset_content_type_check",
                db::raw!(
                    "content_type in ('image/png', 'image/jpeg', 'image/svg+xml', 'image/webp')"
                ),
            );
        })
        .await?;
    tx.schema()
        .alter("branding", |table| {
            for column in [
                "logo_sha256",
                "president_signature_sha256",
                "secretary_signature_sha256",
            ] {
                table
                    .foreign(["tenant_id", column])
                    .references("brand_asset", ["tenant_id", "sha256"])
                    .name(format!("branding_tenant_id_{column}_fkey"));
            }
        })
        .await?;

    tx.schema()
        .create("tenant_profile", |table| {
            ente(table, "tenant_profile");
            table.text("profile_code");
            table.integer("profile_version");
            table.timestamp("applied_at").default(adesso());
            table.primary(["tenant_id", "profile_code"]);
        })
        .await?;

    tx.schema()
        .create("term_label", |table| {
            ente(table, "term_label");
            table.uuid("id").default(db::raw!("uuidv7()"));
            // null = tutto l'ente; un'unità sostituisce l'ente per le sue pagine
            table.uuid("section_id").nullable();
            table.text("term");
            // per lingua: [singolare, plurale], es. {"it": ["allievo", "allievi"]}
            table.jsonb("labels");
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "section_id"])
                .references("section", ["tenant_id", "id"])
                .cascade_on_delete()
                .name("term_label_tenant_id_section_id_fkey");
            table.check(
                "term_label_term_check",
                db::raw!(
                    "term in ('section', 'offer', 'participant', 'staff', 'occurrence', 'event', 'space')"
                ),
            );
            table.check(
                "term_label_labels_check",
                db::raw!("jsonb_typeof(labels) = 'object'"),
            );
        })
        .await?;
    // un'etichetta per termine nell'ente e una per unità: section_id null conta come valore
    tx.query(
        "alter table term_label add constraint term_label_tenant_id_section_id_term_key
            unique nulls not distinct (tenant_id, section_id, term)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("config_snapshot", |table| {
            ente(table, "config_snapshot");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("direction");
            table.text("format_version");
            table.jsonb("sections");
            table.text("sha256");
            // per l'import: `dry_run` o `apply`
            table.text("mode").nullable();
            table.text("status");
            table.jsonb("diff").nullable();
            // profilo da cui viene (applicazione di un profilo)
            table.text("profile_code").nullable();
            table.integer("profile_version").nullable();
            table.uuid("operation_id").nullable();
            table
                .uuid("account_id")
                .nullable()
                .default(db::raw!("app_setting_uuid('app.account_id')"));
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table.check(
                "config_snapshot_direction_check",
                db::raw!("direction in ('export', 'import')"),
            );
            table.check(
                "config_snapshot_sections_check",
                db::raw!("jsonb_typeof(sections) = 'array'"),
            );
            table.check(
                "config_snapshot_mode_check",
                db::raw!("mode in ('dry_run', 'apply')"),
            );
            table.check(
                "config_snapshot_status_check",
                db::raw!("status in ('valid', 'invalid', 'applied', 'failed')"),
            );
        })
        .await?;

    // Festività e chiusure dell'ente (5/11/2026): le lezioni che cadono in quei giorni diventano
    // «Festività» da sole, ma restano modificabili; togliendo la festività tornano da registrare
    // se nessuno le ha cambiate (`occurrence.holiday_id` dice quali ha segnato lei).
    tx.schema()
        .create("holiday", |table| {
            ente(table, "holiday");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.date("starts_on");
            table.date("ends_on");
            table.text("name");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table.check(
                "holiday_name_check",
                db::raw!(
                    "length(trim(both from name)) >= 1 and length(trim(both from name)) <= 120"
                ),
            );
            table.check("holiday_check", db::raw!("ends_on >= starts_on"));
            table
                .index(["tenant_id", "starts_on"])
                .name("holiday_tenant_id_starts_on_idx");
        })
        .await?;

    // Widget configurabili (5/11/2026), come in pretix: ogni widget ha un codice, mostra gli
    // eventi, le attività o la prenotazione degli spazi (tutti, o uno solo per codice) e ha il suo
    // stile (colori, angoli, carattere). La pagina /widget/w/<codice> lo mostra nei siti autorizzati.
    tx.schema()
        .create("widget", |table| {
            ente(table, "widget");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.text("name");
            table.text("kind");
            // il codice dell'evento o dello spazio da mostrare da solo; null = tutti
            table.text("target").nullable();
            table.jsonb("style").default("{}");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("widget_tenant_id_code_key");
            table.check(
                "widget_code_check",
                db::raw!("code ~ '^[a-z0-9][a-z0-9_-]*$'"),
            );
            table.check(
                "widget_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
            table.check(
                "widget_kind_check",
                db::raw!("kind in ('activities', 'spaces')"),
            );
            table.check(
                "widget_style_check",
                db::raw!("jsonb_typeof(style) = 'object'"),
            );
        })
        .await?;

    // /widget/… si incorniciano solo da queste origini (Content-Security-Policy frame-ancestors).
    tx.schema()
        .create("widget_origin", |table| {
            ente(table, "widget_origin");
            table.text("origin");
            table.primary(["tenant_id", "origin"]);
            table.check(
                "widget_origin_origin_check",
                db::raw!("origin ~ '^https?://[a-z0-9.-]+(:[0-9]{{1,5}})?$'"),
            );
        })
        .await?;

    // Registro delle modifiche: solo inserimenti.
    tx.schema()
        .create("audit_log", |table| {
            ente(table, "audit_log");
            // identità generata dal database (sotto)
            table.big_integer("id");
            table.timestamp("at").default(adesso());
            table.uuid("account_id").nullable();
            // operatore di piattaforma in impersonazione
            table.uuid("operator_id").nullable();
            table.text("action");
            table.text("entity");
            table.uuid("entity_id").nullable();
            table.jsonb("before").nullable();
            table.jsonb("after").nullable();
            table.text("ip").nullable();
            // Raggruppa le scritture di un'operazione (fusione, decesso, import, eliminazione) per
            // poterla annullare.
            table.uuid("operation_id").nullable();
            table.primary(["tenant_id", "id"]);
            table.check(
                "audit_log_action_check",
                db::raw!(
                    "action in ('create', 'update', 'delete', 'read', 'login', 'export', 'impersonate',
                        'restore', 'purge', 'merge', 'undo', 'mcp')"
                ),
            );
            table
                .index(["tenant_id", "entity", "entity_id"])
                .name("audit_log_entity");
        })
        .await?;
    // `generated always`: nessuno sceglie il numero di una riga del registro
    tx.query("alter table audit_log alter column id add generated always as identity")
        .statement()
        .await?;
    tx.query(
        "create index audit_log_operation on audit_log (tenant_id, operation_id)
            where operation_id is not null",
    )
    .statement()
    .await?;

    // "Succede qualcosa" (iscrizione creata, pagamento registrato): scritto dall'API nella stessa
    // transazione della modifica; lo leggono webhook, automazioni e notifiche (analisi §19).
    tx.schema()
        .create("domain_event", |table| {
            ente(table, "domain_event");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("type");
            table.text("subject_table");
            table.uuid("subject_id").nullable();
            table.timestamp("occurred_at").default(adesso());
            table
                .uuid("account_id")
                .nullable()
                .default(db::raw!("app_setting_uuid('app.account_id')"));
            table
                .uuid("operation_id")
                .nullable()
                .default(db::raw!("app_setting_uuid('app.operation_id')"));
            table.jsonb("payload").default("{}");
            table.primary(["tenant_id", "id"]);
            table.check(
                "domain_event_type_check",
                db::raw!("type ~ '^[a-z_]+(\\.[a-z_]+)+$'"),
            );
            table
                .index(["tenant_id", "subject_table", "subject_id"])
                .name("domain_event_subject");
            table
                .index(["tenant_id", "type", "occurred_at"])
                .name("domain_event_type");
        })
        .await?;
    Ok(())
}
