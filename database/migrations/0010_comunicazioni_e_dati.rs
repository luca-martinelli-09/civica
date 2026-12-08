//! Messaggi, notifiche, webhook, esportazioni e importazioni.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce per
//! nome); restano SQL gli indici parziali o con colonne `desc`, le funzioni e i trigger dei webhook.
use laravel::db::schema::Blueprint;
use laravel::db::sqlx::AssertSqlSafe;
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
        .create("message", |table| {
            ente(table, "message");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id").nullable();
            table.text("recipient");
            table.text("template");
            table.text("locale");
            table.text("subject").nullable();
            table.jsonb("payload").default("{}");
            table.text("status").default("queued");
            table.timestamp("queued_at").default(adesso());
            table.timestamp("sent_at").nullable();
            table.text("provider_ref").nullable();
            table.text("error").nullable();
            table.text("channel").default("email");
            table.primary(["tenant_id", "id"]);
            rif(table, "message", "person_id", "person", false);
            table.index(["tenant_id", "person_id"]).name("message_person");
            table.check(
                "message_status_check",
                db::raw!("status in ('queued', 'sent', 'failed', 'bounced')"),
            );
            table.check(
                "message_channel_check",
                db::raw!("channel in ('email', 'sms', 'push', 'telegram', 'post')"),
            );
        })
        .await?;

    // tipi di consenso dell'ente: i suoi e le modifiche ai cinque di sempre (che restano nel codice)
    tx.schema()
        .create("consent_kind", |table| {
            ente(table, "consent_kind");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n").nullable();
            table.boolean("required");
            table.timestamp("archived_at").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("consent_kind_tenant_id_code_key");
            table.check(
                "consent_kind_code_check",
                db::raw!("code ~ '^[a-z0-9][a-z0-9_-]*$'"),
            );
            table.check(
                "consent_kind_name_i18n_check",
                db::raw!("name_i18n is null or i18n_ok(name_i18n)"),
            );
            // un tipo di sempre senza nome usa la traduzione; uno dell'ente il nome lo deve avere
            table.check(
                "consent_kind_name_check",
                db::raw!(
                    "name_i18n is not null or code in ('privacy', 'images', 'regulation', 'marketing', 'code_of_conduct')"
                ),
            );
        })
        .await?;

    // informative e regolamenti, versionati per lingua (§14.1)
    tx.schema()
        .create("notice", |table| {
            ente(table, "notice");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("legal_entity_id");
            table.text("kind");
            table.text("version");
            table.text("locale");
            table.text("title");
            table.text("body");
            table.timestamp("published_at").nullable();
            table.timestamp("retired_at").nullable();
            table.small_integer("self_consent_age").nullable();
            table.text("guardian_signature_rule").default("one");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "legal_entity_id", "kind", "version", "locale"])
                .name("notice_tenant_id_legal_entity_id_kind_version_locale_key");
            rif(table, "notice", "legal_entity_id", "legal_entity", false);
            table.check(
                "notice_self_consent_age_check",
                db::raw!("(self_consent_age >= 0) and (self_consent_age <= 18)"),
            );
            table.check(
                "notice_guardian_signature_rule_check",
                db::raw!("guardian_signature_rule in ('one', 'one_with_declaration', 'both')"),
            );
        })
        .await?;
    tx.schema()
        .alter("consent", |table| {
            rif(table, "consent", "notice_id", "notice", false);
        })
        .await?;

    // `news` (avvisi), `digest` (riepilogo serale per la segreteria); senza riga vale il predefinito: acceso
    tx.schema()
        .create("notification_preference", |table| {
            ente(table, "notification_preference");
            table.uuid("person_id");
            table.text("category");
            table.boolean("enabled");
            table.timestamp("updated_at").default(adesso());
            table.primary(["tenant_id", "person_id", "category"]);
            rif(table, "notification_preference", "person_id", "person", false);
            table.check(
                "notification_preference_category_check",
                db::raw!("category = 'digest'"),
            );
        })
        .await?;

    // fin dove è arrivato il riepilogo serale delle iscrizioni
    tx.schema()
        .create("notification_digest", |table| {
            ente(table, "notification_digest");
            table.text("kind");
            table.timestamp("sent_until");
            table.date("sent_on");
            table.primary(["tenant_id", "kind"]);
        })
        .await?;

    // il link di disiscrizione di un'email facoltativa: solo l'hash
    tx.schema()
        .create("unsubscribe_token", |table| {
            ente(table, "unsubscribe_token");
            table.binary("token_hash");
            table.uuid("person_id");
            table.text("category");
            table.timestamp("created_at").default(adesso());
            table.primary(["token_hash"]);
            rif(table, "unsubscribe_token", "person_id", "person", false);
        })
        .await?;

    tx.schema()
        .create("webhook_subscription", |table| {
            ente(table, "webhook_subscription");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            table.text("event_type");
            // solo per `booking.time`: da quale orario e con quale scarto (negativo = prima)
            table.text("anchor").nullable();
            table.integer("offset_minutes").default(0);
            // uguaglianze sul contenuto dell'evento (es. {"space_id": "…"})
            table.jsonb("filters").default("{}");
            table.text("url");
            table.text("secret");
            // oltre questo ritardo una consegna a tempo non parte più
            table.integer("max_delay_minutes").default(60);
            table.boolean("active").default(true);
            table.uuid("created_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "webhook_subscription", "created_by_account_id", "account", false);
            table.check(
                "webhook_subscription_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
            table.check(
                "webhook_subscription_event_type_check",
                db::raw!("event_type in ('booking.time', 'booking.created', 'booking.updated', 'booking.cancelled', 'enrollment.created', 'enrollment.status_changed', 'payment.succeeded', 'person.created')"),
            );
            table.check(
                "webhook_subscription_anchor_check",
                db::raw!("anchor in ('start', 'end')"),
            );
            table.check(
                "webhook_subscription_filters_check",
                db::raw!("jsonb_typeof(filters) = 'object'"),
            );
            table.check("webhook_subscription_url_check", db::raw!("url ~ '^https?://'"));
            table.check(
                "webhook_subscription_max_delay_minutes_check",
                db::raw!("max_delay_minutes > 0"),
            );
            table.check(
                "webhook_subscription_check",
                db::raw!("(event_type = 'booking.time') = (anchor is not null)"),
            );
        })
        .await?;

    tx.schema()
        .create("webhook_delivery", |table| {
            ente(table, "webhook_delivery");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("subscription_id");
            // l'evento di dominio, o la prenotazione per gli eventi a tempo
            table.text("event_key");
            table.text("event_type");
            table.timestamp("scheduled_at");
            table.text("status").default("pending");
            table.jsonb("payload");
            table.integer("attempts").default(0);
            table.integer("response_code").nullable();
            table.integer("duration_ms").nullable();
            table.text("error").nullable();
            table.timestamp("delivered_at").nullable();
            // accodata come job di Laravel (webhooks::dispatch_due); torna vuota se si riprogramma
            table.timestamp("queued_at").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "subscription_id", "event_key"])
                .name("webhook_delivery_tenant_id_subscription_id_event_key_key");
            rif(table, "webhook_delivery", "subscription_id", "webhook_subscription", true);
            table.check(
                "webhook_delivery_status_check",
                db::raw!("status in ('pending', 'sent', 'failed', 'cancelled', 'skipped')"),
            );
        })
        .await?;
    // le consegne più recenti per prime
    tx.query("create index webhook_delivery_recent on webhook_delivery (tenant_id, scheduled_at desc)")
        .statement()
        .await?;
    // le consegne in attesa e non ancora accodate
    tx.query("create index webhook_delivery_due on webhook_delivery (tenant_id, scheduled_at) where (status = 'pending' and queued_at is null)")
        .statement()
        .await?;

    // Gli enti con consegne da accodare: il task che le accoda (ogni 5 secondi) passa solo da questi,
    // ognuno con la sua RLS, invece di aprire una transazione per ogni ente.
    tx.schema()
        .create("platform.webhook_pending", |table| {
            table.uuid("tenant_id");
            table.primary(["tenant_id"]);
            table
                .foreign(["tenant_id"])
                .references("platform.tenant", ["id"])
                .name("webhook_pending_tenant_id_fkey")
                .cascade_on_delete();
        })
        .await?;

    tx.schema()
        .create("export_template", |table| {
            ente(table, "export_template");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            // `members` o `enrolled`
            table.text("dataset");
            table.jsonb("columns");
            // filtri dell'elenco (`section_id` per gli iscritti, `legal_entity_id` per i soci)
            table.jsonb("filters").default("{}");
            table.text("format").default("xlsx");
            // invio mensile: giorno del mese, destinatari e l'indirizzo dell'ente per il link
            table.small_integer("schedule_day").nullable();
            table.jsonb("recipients").default("[]");
            table.text("origin").nullable();
            table.date("last_sent_on").nullable();
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "export_template", "created_by_account_id", "account", false);
            table.check(
                "export_template_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
            table.check(
                "export_template_dataset_check",
                db::raw!("dataset ~ '^[a-z][a-z_]*$'"),
            );
            table.check(
                "export_template_columns_check",
                db::raw!("(jsonb_typeof(columns) = 'array') and (columns <> '[]'::jsonb)"),
            );
            table.check(
                "export_template_filters_check",
                db::raw!("jsonb_typeof(filters) = 'object'"),
            );
            table.check("export_template_format_check", db::raw!("format in ('xlsx', 'csv')"));
            table.check(
                "export_template_schedule_day_check",
                db::raw!("(schedule_day >= 1) and (schedule_day <= 28)"),
            );
            table.check(
                "export_template_recipients_check",
                db::raw!("jsonb_typeof(recipients) = 'array'"),
            );
            table.check(
                "export_template_check",
                db::raw!("(schedule_day is null) or ((recipients <> '[]'::jsonb) and (origin is not null))"),
            );
        })
        .await?;

    tx.schema()
        .create("export_run", |table| {
            ente(table, "export_run");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("export_template_id");
            // `manual` (in background) o `schedule` (invio mensile)
            table.text("trigger");
            table.text("status").default("queued");
            table.integer("rows").nullable();
            table.text("file_name").nullable();
            table.text("content_type").nullable();
            // file cifrato sul disco di Laravel (files.rs)
            table.text("path").nullable();
            // link dell'email: solo l'hash, scade
            table.binary("token_hash").nullable();
            table.timestamp("expires_at").nullable();
            table.text("error").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            table.unique(["token_hash"]).name("export_run_token_hash_key");
            rif(table, "export_run", "export_template_id", "export_template", true);
            rif(table, "export_run", "created_by_account_id", "account", false);
            table.check(
                "export_run_trigger_check",
                db::raw!("trigger in ('manual', 'schedule')"),
            );
            table.check(
                "export_run_status_check",
                db::raw!("status in ('queued', 'done', 'failed')"),
            );
        })
        .await?;

    tx.schema()
        .create("import_mapping", |table| {
            ente(table, "import_mapping");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("kind");
            table.text("name");
            // intestazione del file → campo
            table.jsonb("mapping");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "kind", "name"])
                .name("import_mapping_tenant_id_kind_name_key");
            table.check(
                "import_mapping_kind_check",
                db::raw!("kind in ('members', 'installments', 'loans')"),
            );
            table.check(
                "import_mapping_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
            table.check(
                "import_mapping_mapping_check",
                db::raw!("jsonb_typeof(mapping) = 'object'"),
            );
        })
        .await?;

    tx.schema()
        .create("import_run", |table| {
            ente(table, "import_run");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("kind");
            table.text("file_name");
            // file cifrato sul disco di Laravel (files.rs)
            table.text("path");
            table.text("status").default("ready");
            table.jsonb("mapping").nullable();
            // report di quadratura dell'ultima prova o dell'import
            table.jsonb("report").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.timestamp("imported_at").nullable();
            table.timestamp("undone_at").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "import_run", "created_by_account_id", "account", false);
            table.check(
                "import_run_kind_check",
                db::raw!("kind in ('members', 'installments', 'loans', 'civicrm')"),
            );
            table.check(
                "import_run_status_check",
                db::raw!("status in ('ready', 'done', 'undone')"),
            );
        })
        .await?;

    tx.schema()
        .create("import_row", |table| {
            ente(table, "import_row");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("run_id");
            table.integer("line");
            table.text("entity");
            table.uuid("entity_id");
            table.text("external_ref").nullable();
            table.boolean("created").default(true);
            table.primary(["tenant_id", "id"]);
            rif(table, "import_row", "run_id", "import_run", true);
            table.check(
                "import_row_entity_check",
                db::raw!("entity in ('person', 'membership', 'charge', 'asset_loan', 'guardianship', 'enrollment', 'cash_entry')"),
            );
        })
        .await?;
    // lo stesso riferimento esterno non si importa due volte
    tx.query("create unique index import_row_external_ref on import_row (tenant_id, entity, external_ref) where (external_ref is not null)")
        .statement()
        .await?;

    // Una consegna nuova o riprogrammata: si accoderà come job di Laravel al suo orario.
    tx.query(
        r#"create function webhook_enqueue(delivery webhook_delivery) returns void
    language sql
    as $$
    update webhook_delivery set queued_at = null
     where tenant_id = delivery.tenant_id and id = delivery.id;
    insert into platform.webhook_pending (tenant_id) values (delivery.tenant_id) on conflict do nothing;
$$;"#,
    )
    .statement()
    .await?;

    // Ogni evento di dominio genera le consegne dei webhook iscritti.
    tx.query(
        r#"create function webhook_on_event() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // Una prenotazione crea l'evento di dominio e programma le consegne a tempo.
    tx.query(
        r#"create function webhook_on_booking() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // Le iscrizioni producono gli eventi `enrollment.created` e `enrollment.status_changed`.
    tx.query(
        r#"create function webhook_on_enrollment() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // Un pagamento riuscito produce l'evento `payment.succeeded`.
    tx.query(
        r#"create function webhook_on_payment() returns trigger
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
end $$;"#,
    )
    .statement()
    .await?;

    // Il trigger `webhook` su `domain_event`.
    tx.query(
        r#"create trigger webhook
    after insert
    on domain_event
    for each row
    execute function webhook_on_event();"#,
    )
    .statement()
    .await?;

    // Il trigger `webhook` su `booking`.
    tx.query(
        r#"create trigger webhook
    after insert or update
    on booking
    for each row
    execute function webhook_on_booking();"#,
    )
    .statement()
    .await?;

    // Il trigger `webhook` su `enrollment`.
    tx.query(
        r#"create trigger webhook
    after insert or update
    on enrollment
    for each row
    execute function webhook_on_enrollment();"#,
    )
    .statement()
    .await?;

    // Il trigger `webhook` su `payment`.
    tx.query(
        r#"create trigger webhook
    after insert or update
    on payment
    for each row
    execute function webhook_on_payment();
"#,
    )
    .statement()
    .await?;
    // Allegati e immagini di ogni modello (documenti, beni, spese, cose da fare, progetti, persone,
    // organizzazioni): una riga per file, i byte cifrati sul disco di Laravel (files.rs). Il
    // proprietario è polimorfico, quindi senza chiave esterna: lo tolgono i trigger qui sotto. Fuori
    // dall'audit per non copiarne i byte.
    tx.schema()
        .create("media", |table| {
            ente(table, "media");
            table.uuid("id").default(db::raw!("uuidv7()"));
            // `text`, non i `string` di `uuid_morphs`, e un solo indice (quello con la collezione)
            table.text("model_type");
            table.uuid("model_id");
            table.text("collection");
            table.text("file_name");
            table.text("content_type");
            // size_bytes nulla nei giustificativi delle spese caricati prima che la avessero; sha256 nulla anche
            // nei file di beni e cose da fare copiati dalle tabelle vecchie
            table.integer("size_bytes").nullable();
            table.text("sha256").nullable();
            // i byte sono cifrati anche con la chiave del documento particolare (art. 9)
            table.boolean("encrypted").default(false);
            table.jsonb("custom_properties").default("{}");
            table.text("path");
            table.uuid("uploaded_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "media", "uploaded_by_account_id", "account", false);
            table
                .index(["tenant_id", "model_type", "model_id", "collection"])
                .name("media_tenant_id_model_idx");
            table.check(
                "media_collection_check",
                db::raw!(
                    "(model_type, collection) in (('person_document', 'file'), ('asset', 'files'), ('expense', 'attachment'), ('task', 'files'), ('project', 'avatar'), ('person', 'photo'), ('organization', 'photo'))"
                ),
            );
            table.check(
                "media_file_name_check",
                db::raw!("(length(file_name) >= 1) and (length(file_name) <= 200)"),
            );
            table.check(
                "media_size_bytes_check",
                db::raw!("(size_bytes is null) or (size_bytes > 0)"),
            );
            table.check(
                "media_custom_properties_check",
                db::raw!("jsonb_typeof(custom_properties) = 'object'"),
            );
        })
        .await?;
    // le collezioni da un file solo (tutte tranne `files`): una riga per proprietario
    tx.query("create unique index media_single_key on media (tenant_id, model_type, model_id, collection) where (collection <> 'files')")
        .statement()
        .await?;
    // un proprietario tolto porta con sé i suoi media (anche a cascata: il trigger scatta sulle
    // righe cancellate dalle chiavi esterne); il file sul disco lo toglie il lavoro `media-orfani`
    tx.query(
        r#"create function media_owner_deleted() returns trigger
    language plpgsql as $$
begin
    delete from media where model_type = tg_argv[0] and model_id = old.id;
    return old;
end $$;"#,
    )
    .statement()
    .await?;
    for tabella in ["person_document", "asset", "expense", "task", "project", "person", "organization"] {
        tx.query(AssertSqlSafe(format!(
            "create trigger media_owner_deleted after delete on {tabella} for each row execute function media_owner_deleted('{tabella}')"
        )))
        .statement()
        .await?;
    }
    Ok(())
}
