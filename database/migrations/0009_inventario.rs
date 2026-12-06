//! Beni, categorie, scorte, prestiti, revisioni, inventari e richieste.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce per
//! nome); restano SQL gli indici parziali.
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
        .create("asset_category", |table| {
            ente(table, "asset_category");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            // `item` bene singolo con matricola, `stock` articolo a quantità per variante
            table.text("mode").default("item");
            table.uuid("variant_option_list_id").nullable();
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table.unique(["tenant_id", "code"]).name("asset_category_tenant_id_code_key");
            rif(table, "asset_category", "variant_option_list_id", "option_list", false);
            table.check(
                "asset_category_code_check",
                db::raw!("code ~ '^[a-z0-9][a-z0-9_-]*$'"),
            );
            table.check("asset_category_name_i18n_check", db::raw!("i18n_ok(name_i18n)"));
            table.check("asset_category_mode_check", db::raw!("mode in ('item', 'stock')"));
        })
        .await?;
    tx.schema()
        .alter("custom_field_group", |table| {
            rif(table, "custom_field_group", "asset_category_id", "asset_category", false);
        })
        .await?;

    tx.schema()
        .create("asset", |table| {
            ente(table, "asset");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("asset_category_id");
            table.uuid("section_id");
            table.text("code");
            table.text("name");
            table.text("serial_number").nullable();
            table.text("location").nullable();
            table.text("status").default("available");
            table.text("condition").default("good");
            table.jsonb("custom").default("{}");
            // provenienza: `{"kind": "purchase|donation|grant", "supplier", "date", "value_cents"}`
            table.jsonb("acquisition").nullable();
            table.big_integer("value_cents").nullable();
            table.date("disposed_on").nullable();
            table.text("disposal_reason").nullable();
            table.timestamp("created_at").default(adesso());
            table.jsonb("accessories").default("[]");
            table.primary(["tenant_id", "id"]);
            table.unique(["tenant_id", "code"]).name("asset_tenant_id_code_key");
            rif(table, "asset", "asset_category_id", "asset_category", false);
            rif(table, "asset", "section_id", "section", false);
            table.index(["tenant_id", "location"]).name("asset_tenant_id_location_idx");
            table.check("asset_code_check", db::raw!("code ~ '^[A-Z0-9][A-Z0-9-]*$'"));
            table.check("asset_name_check", db::raw!("length(trim(both from name)) > 0"));
            table.check("asset_custom_check", db::raw!("jsonb_typeof(custom) = 'object'"));
            table.check("asset_value_cents_check", db::raw!("value_cents >= 0"));
            table.check(
                "asset_accessories_check",
                db::raw!("jsonb_typeof(accessories) = 'array'"),
            );
        })
        .await?;

    tx.schema()
        .create("asset_stock", |table| {
            ente(table, "asset_stock");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("asset_category_id");
            table.uuid("section_id");
            // codice dall'elenco delle varianti della categoria (la taglia); vuoto se non ha varianti
            table.text("variant").default("");
            table.text("location").default("");
            table.integer("quantity_total");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "asset_category_id", "section_id", "variant", "location"])
                .name("asset_stock_tenant_id_asset_category_id_section_id_variant__key");
            rif(table, "asset_stock", "asset_category_id", "asset_category", false);
            rif(table, "asset_stock", "section_id", "section", false);
            table.check("asset_stock_quantity_total_check", db::raw!("quantity_total >= 0"));
        })
        .await?;

    tx.schema()
        .create("asset_loan", |table| {
            ente(table, "asset_loan");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("asset_id").nullable();
            table.uuid("asset_stock_id").nullable();
            table.integer("quantity").default(1);
            table.uuid("person_id").nullable();
            table.uuid("organization_id").nullable();
            // codice dell'elenco `loan_kinds` (dotazione, comodato, noleggio, prestito temporaneo)
            table.text("kind");
            table.uuid("enrollment_id").nullable();
            table.date("starts_on").default(oggi());
            table.date("due_on").nullable();
            table.date("returned_on").nullable();
            table.text("condition_out").nullable();
            table.text("condition_in").nullable();
            table.jsonb("accessories").default("[]");
            table.uuid("deposit_charge_id").nullable();
            table.text("note").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("by_account_id").nullable();
            table.date("signed_received_on").nullable();
            // Restituzione parziale: il bene rientra ma qualche accessorio no (la custodia, il bocchino).
            // La consegna ricorda quelli mancanti, che restano negli avvisi finché non rientrano.
            table.jsonb("accessories_missing").default("[]");
            table.primary(["tenant_id", "id"]);
            rif(table, "asset_loan", "asset_id", "asset", false);
            rif(table, "asset_loan", "asset_stock_id", "asset_stock", false);
            rif(table, "asset_loan", "person_id", "person", false);
            rif(table, "asset_loan", "organization_id", "organization", false);
            rif(table, "asset_loan", "enrollment_id", "enrollment", false);
            rif(table, "asset_loan", "deposit_charge_id", "charge", false);
            rif(table, "asset_loan", "by_account_id", "account", false);
            table.check(
                "asset_loan_check",
                db::raw!("(asset_id is null) <> (asset_stock_id is null)"),
            );
            table.check("asset_loan_check1", db::raw!("(asset_id is null) or (quantity = 1)"));
            table.check(
                "asset_loan_check2",
                db::raw!("(person_id is null) <> (organization_id is null)"),
            );
            table.check("asset_loan_check3", db::raw!("(due_on is null) or (due_on >= starts_on)"));
            table.check(
                "asset_loan_check4",
                db::raw!("(returned_on is null) or (returned_on >= starts_on)"),
            );
            table.check("asset_loan_quantity_check", db::raw!("quantity > 0"));
        })
        .await?;
    // un bene singolo ha un solo prestito aperto
    tx.query("create unique index asset_loan_open on asset_loan (tenant_id, asset_id) where ((returned_on is null) and (asset_id is not null))")
        .statement()
        .await?;
    // i prestiti aperti di una persona
    tx.query("create index asset_loan_tenant_id_person_id_idx on asset_loan (tenant_id, person_id) where (returned_on is null)")
        .statement()
        .await?;

    tx.schema()
        .create("asset_maintenance", |table| {
            ente(table, "asset_maintenance");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("asset_id");
            table.date("done_on");
            table.text("provider").nullable();
            table.big_integer("cost_cents").nullable();
            table.text("outcome").nullable();
            table.date("next_due").nullable();
            // Promemoria delle revisioni dei beni: la revisione prevista nei prossimi 14 giorni (o passata)
            // va, una volta sola, nell'email a chi gestisce l'inventario.
            table.date("reminded_on").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "asset_maintenance", "asset_id", "asset", true);
            table.check("asset_maintenance_cost_cents_check", db::raw!("cost_cents >= 0"));
        })
        .await?;

    tx.schema()
        .create("inventory_session", |table| {
            ente(table, "inventory_session");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("location");
            table.timestamp("started_at").default(adesso());
            table.timestamp("closed_at").nullable();
            table.uuid("by_account_id").nullable();
            table.text("note").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "inventory_session", "by_account_id", "account", false);
            table.check(
                "inventory_session_location_check",
                db::raw!("length(trim(both from location)) > 0"),
            );
        })
        .await?;

    tx.schema()
        .create("inventory_check", |table| {
            ente(table, "inventory_check");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("session_id");
            table.uuid("asset_id").nullable();
            // il codice letto, anche di un bene non registrato
            table.text("code");
            table.text("result");
            table.text("condition").nullable();
            table.timestamp("at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "session_id", "code"])
                .name("inventory_check_tenant_id_session_id_code_key");
            rif(table, "inventory_check", "session_id", "inventory_session", true);
            rif(table, "inventory_check", "asset_id", "asset", false);
            table.check(
                "inventory_check_result_check",
                db::raw!("result in ('found', 'missing', 'changed', 'unregistered')"),
            );
        })
        .await?;

    // Foto e allegati di un bene dell'inventario (lo strumento, la divisa, la fattura d'acquisto):
    // più file per bene, PDF e immagini. Niente trigger d'audit: i byte non vanno nel registro.
    tx.schema()
        .create("asset_file", |table| {
            ente(table, "asset_file");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("asset_id");
            table.text("file_name");
            table.text("content_type");
            table.integer("size_bytes");
            // file cifrato sul disco di Laravel (files.rs)
            table.text("path");
            table.uuid("uploaded_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "asset_file", "asset_id", "asset", true);
            rif(table, "asset_file", "uploaded_by_account_id", "account", false);
            table.index(["tenant_id", "asset_id"]).name("asset_file_tenant_id_asset_id_idx");
            table.check(
                "asset_file_file_name_check",
                db::raw!("(length(file_name) >= 1) and (length(file_name) <= 200)"),
            );
            table.check("asset_file_size_bytes_check", db::raw!("size_bytes > 0"));
        })
        .await?;

    // Richieste di un bene dal portale: la famiglia chiede uno strumento (o una divisa) per sé o per un
    // figlio; la segreteria la segna come evasa (con la consegna) o rifiutata, con una nota.
    tx.schema()
        .create("loan_request", |table| {
            ente(table, "loan_request");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.uuid("asset_category_id");
            table.text("note").nullable();
            table.text("status").default("open");
            table.text("decision_note").nullable();
            table.timestamp("decided_at").nullable();
            table.uuid("requested_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "loan_request", "person_id", "person", false);
            rif(table, "loan_request", "asset_category_id", "asset_category", false);
            rif(table, "loan_request", "requested_by_account_id", "account", false);
            table.index(["tenant_id", "status"]).name("loan_request_tenant_id_status_idx");
            table.check("loan_request_note_check", db::raw!("length(note) <= 1000"));
            table.check(
                "loan_request_status_check",
                db::raw!("status in ('open', 'fulfilled', 'rejected')"),
            );
            table.check(
                "loan_request_decision_note_check",
                db::raw!("length(decision_note) <= 1000"),
            );
        })
        .await?;
    Ok(())
}
