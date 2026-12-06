//! Spazi, chiusure e occupazioni, tariffe e periodi, prenotazioni, carnet, ingressi.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce per
//! nome); restano SQL i vincoli di esclusione (`tsrange`) e gli indici parziali.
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
        .create("space", |table| {
            ente(table, "space");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("section_id");
            table.uuid("parent_space_id").nullable();
            table.text("code");
            table.jsonb("name_i18n");
            table.integer("capacity").nullable();
            table.boolean("active").default(true);
            table.timestamp("created_at").default(adesso());
            table.integer("party_min").nullable();
            table.integer("party_max").nullable();
            table.jsonb("opening_hours").nullable();
            table.jsonb("booking_rules").nullable();
            table.jsonb("booking_form").default("{}");
            table.text("booking_access").default("registered");
            table.jsonb("booking_condition").nullable();
            table.integer("shared_capacity").nullable();
            table.uuid("price_list_id").nullable();
            // Periodi di apertura e di chiusura degli spazi (7/11/2026), per gli spazi usati come biglietteria
            // (museo, parcheggio). L'orario normale dello spazio resta; un periodo di apertura lo sostituisce
            // nei giorni che copre, con le sue fasce (durata del turno, capienza e tariffario per fascia), e
            // un periodo di chiusura toglie i turni. Le date valgono con l'anno o ogni anno (`yearly`: conta
            // solo giorno e mese, anche a cavallo d'anno). Fra più periodi vince il primo in elenco (`sort`).
            table.boolean("closed_on_holidays").default(false);
            // Prenotazioni e biglietteria (7/11/2026): spazi ed eventi in un solo motore. Lo spazio prende la
            // tipologia (solo per mostrarlo: sala, campo, museo, visita, evento…), descrizione e luogo, lo
            // stato di prenotazione al posto di «prenotabile» (bozza, attivo, concluso, annullato) e i tag;
            // anche le prenotazioni hanno i tag. I webhook delle prenotazioni portano tag, tipologia e codice
            // dello spazio, e si filtrano anche su quelli.
            table.text("kind").default("room");
            table.text("description").nullable();
            table.text("location").nullable();
            table.jsonb("tags").default("[]");
            table.text("booking_status").default("draft");
            table.boolean("codes_per_person").default(false);
            table.primary(["tenant_id", "id"]);
            table.unique(["tenant_id", "code"]).name("space_tenant_id_code_key");
            rif(table, "space", "section_id", "section", false);
            rif(table, "space", "parent_space_id", "space", false);
            rif(table, "space", "price_list_id", "price_list", false);
            table.check("space_code_check", codice());
            table.check("space_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check("space_capacity_check", db::raw!("capacity > 0"));
            table.check("space_party_min_check", db::raw!("party_min > 0"));
            table.check("space_party_max_check", db::raw!("party_max > 0"));
            table.check("space_opening_hours_check", db::raw!("jsonb_typeof(opening_hours) = 'object'"));
            table.check("space_booking_rules_check", db::raw!("jsonb_typeof(booking_rules) = 'object'"));
            table.check(
                "space_booking_access_check",
                db::raw!("booking_access in ('public', 'registered', 'members')"),
            );
            table.check(
                "space_booking_condition_check",
                db::raw!("jsonb_typeof(booking_condition) = 'object'"),
            );
            table.check("space_shared_capacity_check", db::raw!("shared_capacity > 0"));
            table.check(
                "space_kind_check",
                db::raw!("kind in ('room', 'court', 'museum', 'tour', 'event', 'parking', 'restaurant', 'other')"),
            );
            table.check("space_tags_check", db::raw!("jsonb_typeof(tags) = 'array'"));
            table.check(
                "space_booking_status_check",
                db::raw!("booking_status in ('draft', 'published', 'hidden', 'closed', 'cancelled')"),
            );
            table.check("space_check", db::raw!("(parent_space_id is null) or (parent_space_id <> id)"));
            table.check(
                "space_check1",
                db::raw!("(party_min is null) or (party_max is null) or (party_min <= party_max)"),
            );
        })
        .await?;
    tx.schema()
        .alter("offer_schedule", |table| {
            rif(table, "offer_schedule", "space_id", "space", false);
        })
        .await?;

    tx.schema()
        .create("space_closure", |table| {
            ente(table, "space_closure");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("space_id");
            table.timestamp("starts_at");
            table.timestamp("ends_at");
            table.text("reason");
            table.uuid("created_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "space_closure", "space_id", "space", false);
            rif(table, "space_closure", "created_by_account_id", "account", false);
            table.check("space_closure_period_check", db::raw!("starts_at < ends_at"));
            table.check("space_closure_reason_check", db::raw!("length(trim(both from reason)) > 0"));
        })
        .await?;

    tx.schema()
        .create("space_occupation", |table| {
            ente(table, "space_occupation");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("space_id");
            table.timestamp("starts_at");
            table.timestamp("ends_at");
            table.text("source");
            table.uuid("source_id");
            // lo spazio richiesto: le righe dei sottospazi lo ripetono
            table.uuid("origin_space_id");
            table.primary(["tenant_id", "id"]);
            rif(table, "space_occupation", "space_id", "space", false);
            rif(table, "space_occupation", "origin_space_id", "space", false);
            table.index(["tenant_id", "source", "source_id"])
                .name("space_occupation_tenant_id_source_source_id_idx");
            table.check("space_occupation_period_check", db::raw!("starts_at < ends_at"));
            table.check(
                "space_occupation_source_check",
                db::raw!("source in ('occurrence', 'booking', 'event', 'closure', 'shared')"),
            );
        })
        .await?;
    // uno spazio non è occupato due volte nello stesso momento
    tx.query("alter table space_occupation add constraint space_occupation_tenant_id_space_id_period_excl exclude using gist (tenant_id with =, space_id with =, tsrange(starts_at, ends_at) with &&)")
        .statement()
        .await?;

    tx.schema()
        .create("space_rate", |table| {
            ente(table, "space_rate");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("space_id");
            table.text("code");
            table.text("label");
            // per_slot: amount_cents a orario prenotato; per_person: amount_cents a persona
            table.text("pricing_mode");
            table.big_integer("amount_cents");
            // fascia in cui vale: giorni e ore (vuoti = sempre); vince la prima per ordine
            table.jsonb("days").nullable();
            table.time("from_time").nullable();
            table.time("to_time").nullable();
            table.small_integer("sort").default(0);
            table.text("revenue_nature_code").default("specific_consideration");
            table.jsonb("condition").nullable();
            table.text("formula").nullable();
            table.big_integer("max_amount_cents").nullable();
            table.integer("version").default(1);
            table.timestamp("retired_at").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "space_rate", "space_id", "space", true);
            table
                .foreign(["revenue_nature_code"])
                .references("platform.revenue_nature", ["code"])
                .name("space_rate_revenue_nature_code_fkey");
            table.check("space_rate_code_check", codice());
            table.check("space_rate_label_check", db::raw!("length(trim(both from label)) > 0"));
            table.check(
                "space_rate_pricing_mode_check",
                db::raw!("pricing_mode in ('per_slot', 'per_person', 'formula')"),
            );
            table.check("space_rate_amount_cents_check", db::raw!("amount_cents >= 0"));
            table.check("space_rate_days_check", db::raw!("jsonb_typeof(days) = 'array'"));
            table.check("space_rate_max_amount_cents_check", db::raw!("max_amount_cents >= 0"));
            table.check("space_rate_check", db::raw!("(pricing_mode = 'formula') = (formula is not null)"));
        })
        .await?;
    // un solo codice vivo per spazio
    tx.query("create unique index space_rate_live_code on space_rate (tenant_id, space_id, code) where (retired_at is null)")
        .statement()
        .await?;

    tx.schema()
        .create("space_period", |table| {
            ente(table, "space_period");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("space_id");
            table.text("code");
            table.text("name");
            table.text("kind");
            table.date("starts_on");
            table.date("ends_on");
            table.boolean("yearly").default(false);
            // come l'orario dello spazio, con le fasce come oggetti: {"mo": [{"from", "to", "minutes",
            // "capacity", "price_list"}]}
            table.jsonb("hours").default("{}");
            table.uuid("price_list_id").nullable();
            table.small_integer("sort").default(0);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "space_id", "code"])
                .name("space_period_tenant_id_space_id_code_key");
            rif(table, "space_period", "space_id", "space", true);
            rif(table, "space_period", "price_list_id", "price_list", false);
            table.check("space_period_code_check", codice());
            table.check("space_period_name_check", db::raw!("length(trim(both from name)) > 0"));
            table.check("space_period_kind_check", db::raw!("kind in ('open', 'closed')"));
            table.check("space_period_hours_check", db::raw!("jsonb_typeof(hours) = 'object'"));
            table.check("space_period_check", db::raw!("yearly or (ends_on >= starts_on)"));
        })
        .await?;

    tx.schema()
        .create("booking", |table| {
            ente(table, "booking");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("space_id");
            table.uuid("person_id");
            table.timestamp("starts_at");
            table.timestamp("ends_at");
            table.integer("party_size").default(1);
            table.text("status").default("held");
            table.timestamp("hold_expires_at").nullable();
            table.jsonb("rate_applied").nullable();
            table.uuid("charge_id").nullable();
            table.text("cancel_reason").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.jsonb("answers").default("{}");
            table.jsonb("attendees").default("[]");
            table.text("code").nullable();
            table.text("payment_method").nullable();
            table.boolean("needs_approval").default(false);
            table.text("link_origin").nullable();
            // Ingresso con la prenotazione (7/11/2026), come un biglietto: il codice nel QR si legge
            // all'ingresso e la prenotazione risulta entrata.
            table.timestamp("checked_in_at").nullable();
            table.jsonb("tags").default("[]");
            table.primary(["tenant_id", "id"]);
            rif(table, "booking", "space_id", "space", false);
            rif(table, "booking", "person_id", "person", false);
            rif(table, "booking", "charge_id", "charge", false);
            rif(table, "booking", "created_by_account_id", "account", false);
            table.index(["tenant_id", "status", "hold_expires_at"])
                .name("booking_tenant_id_status_hold_expires_at_idx");
            table.index(["tenant_id", "space_id", "starts_at"])
                .name("booking_tenant_id_space_id_starts_at_idx");
            table.check("booking_party_size_check", db::raw!("party_size > 0"));
            table.check(
                "booking_status_check",
                db::raw!("status in ('held', 'pending', 'confirmed', 'waitlist', 'rejected', 'cancelled', 'no_show')"),
            );
            table.check("booking_code_check", db::raw!("code ~ '^[A-Z0-9]{{12}}$'"));
            table.check(
                "booking_payment_method_check",
                db::raw!("payment_method in ('online', 'on_site')"),
            );
            table.check("booking_tags_check", db::raw!("jsonb_typeof(tags) = 'array'"));
            table.check("booking_check", db::raw!("ends_at > starts_at"));
        })
        .await?;
    // un solo codice per prenotazione, quando c'è
    tx.query("create unique index booking_code on booking (tenant_id, code) where (code is not null)")
        .statement()
        .await?;

    tx.schema()
        .create("booking_participant", |table| {
            ente(table, "booking_participant");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("booking_id");
            table.uuid("person_id");
            table.uuid("share_charge_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "booking_id", "person_id"])
                .name("booking_participant_tenant_id_booking_id_person_id_key");
            rif(table, "booking_participant", "booking_id", "booking", true);
            rif(table, "booking_participant", "person_id", "person", false);
            rif(table, "booking_participant", "share_charge_id", "charge", false);
        })
        .await?;

    tx.schema()
        .create("booking_pass", |table| {
            ente(table, "booking_pass");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("booking_id");
            table.small_integer("seq");
            table.text("code");
            table.text("holder");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("booking_pass_tenant_id_code_key");
            table
                .unique(["tenant_id", "booking_id", "seq"])
                .name("booking_pass_tenant_id_booking_id_seq_key");
            rif(table, "booking_pass", "booking_id", "booking", true);
            table.check("booking_pass_seq_check", db::raw!("seq > 0"));
            table.check("booking_pass_code_check", db::raw!("code ~ '^[A-Z0-9]{{12}}$'"));
        })
        .await?;

    tx.schema()
        .create("pass", |table| {
            ente(table, "pass");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("enrollment_id");
            table.uuid("person_id");
            table.integer("units_total").nullable();
            table.date("valid_from");
            table.date("valid_to");
            table.jsonb("space_ids").default("[]");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "enrollment_id"])
                .name("pass_tenant_id_enrollment_id_key");
            rif(table, "pass", "enrollment_id", "enrollment", false);
            rif(table, "pass", "person_id", "person", false);
            table.check("pass_units_total_check", db::raw!("units_total > 0"));
            table.check("pass_space_ids_check", db::raw!("jsonb_typeof(space_ids) = 'array'"));
            table.check("pass_check", db::raw!("valid_to >= valid_from"));
        })
        .await?;

    tx.schema()
        .create("pass_use", |table| {
            ente(table, "pass_use");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("pass_id");
            table.uuid("booking_id");
            table.small_integer("units").default(1);
            table.timestamp("used_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "booking_id"])
                .name("pass_use_tenant_id_booking_id_key");
            rif(table, "pass_use", "pass_id", "pass", false);
            rif(table, "pass_use", "booking_id", "booking", false);
            table.check("pass_use_units_check", db::raw!("units > 0"));
        })
        .await?;

    tx.schema()
        .create("checkin_list", |table| {
            ente(table, "checkin_list");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("space_id");
            table.text("code");
            table.text("name");
            table.boolean("allow_offline").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "space_id", "code"])
                .name("checkin_list_tenant_id_space_id_code_key");
            rif(table, "checkin_list", "space_id", "space", true);
            table.check("checkin_list_code_check", codice());
            table.check("checkin_list_name_check", db::raw!("length(trim(both from name)) > 0"));
        })
        .await?;

    tx.schema()
        .create("checkin_access", |table| {
            ente(table, "checkin_access");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("checkin_list_id");
            table.text("label");
            table.binary("code_hash");
            table.timestamp("valid_from").default(adesso());
            table.timestamp("valid_until");
            table.uuid("created_by_account_id").nullable();
            table.timestamp("revoked_at").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code_hash"])
                .name("checkin_access_tenant_id_code_hash_key");
            rif(table, "checkin_access", "checkin_list_id", "checkin_list", true);
            rif(table, "checkin_access", "created_by_account_id", "account", false);
            table.check("checkin_access_label_check", db::raw!("length(trim(both from label)) > 0"));
            table.check("checkin_access_check", db::raw!("valid_until > valid_from"));
        })
        .await?;

    tx.schema()
        .create("checkin", |table| {
            ente(table, "checkin");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("checkin_list_id");
            table.uuid("booking_id");
            table.timestamp("at").default(adesso());
            table.uuid("by_account_id").nullable();
            table.uuid("checkin_access_id").nullable();
            // passaggi registrati senza rete: dispositivo e momento del caricamento
            table.text("device_id").nullable();
            table.timestamp("synced_at").nullable();
            // `duplicate`: lo stesso biglietto passato due volte (da due dispositivi senza rete)
            table.text("conflict").nullable();
            table.uuid("booking_pass_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "checkin", "checkin_list_id", "checkin_list", true);
            rif(table, "checkin", "booking_id", "booking", false);
            rif(table, "checkin", "by_account_id", "account", false);
            rif(table, "checkin", "checkin_access_id", "checkin_access", false);
            rif(table, "checkin", "booking_pass_id", "booking_pass", true);
            table.check("checkin_conflict_check", db::raw!("conflict = 'duplicate'"));
        })
        .await?;
    // un solo passaggio valido per prenotazione e lista
    tx.query("create unique index checkin_once on checkin (tenant_id, checkin_list_id, booking_id) where ((conflict is null) and (booking_pass_id is null))")
        .statement()
        .await?;
    // un solo passaggio valido per biglietto e lista
    tx.query("create unique index checkin_pass_once on checkin (tenant_id, checkin_list_id, booking_pass_id) where ((conflict is null) and (booking_pass_id is not null))")
        .statement()
        .await?;

    // Webhook in entrata (7/11/2026): un link segreto che un dispositivo chiama (un lettore QR o NFC
    // all'ingresso) per fare un'azione nel gestionale; per ora far passare una prenotazione da una
    // lista d'ingresso. Del link si salva solo l'hash: si mostra una volta sola. Le azioni sono
    // pensate per crescere (`action`).
    tx.schema()
        .create("inbound_hook", |table| {
            ente(table, "inbound_hook");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            table.binary("token_hash");
            table.text("action");
            table.uuid("checkin_list_id").nullable();
            table.boolean("active").default(true);
            table.timestamp("created_at").default(adesso());
            table.timestamp("last_used_at").nullable();
            table.integer("uses").default(0);
            table.primary(["tenant_id", "id"]);
            table.unique(["token_hash"]).name("inbound_hook_token_hash_key");
            rif(table, "inbound_hook", "checkin_list_id", "checkin_list", true);
            table.check("inbound_hook_name_check", db::raw!("length(trim(both from name)) > 0"));
            table.check("inbound_hook_action_check", db::raw!("action = 'checkin'"));
            table.check(
                "inbound_hook_check",
                db::raw!("(action <> 'checkin') or (checkin_list_id is not null)"),
            );
        })
        .await?;
    Ok(())
}
