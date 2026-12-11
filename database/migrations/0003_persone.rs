//! Persone, famiglie e tutele, relazioni, campi personalizzati, documenti, modelli, consensi e firme.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce
//! per nome); restano SQL solo gli indici parziali, su espressione o con `desc`, le chiavi esterne
//! con `on delete set null (colonna)`, la funzione che unisce le persone e il trigger dei modelli.
use laravel::db::schema::Blueprint;
use laravel::db::{self, AnyTransaction, Raw};

/// Adesso in UTC: il default degli istanti, `timestamp` senza fuso come in Laravel.
fn adesso() -> Raw {
    db::raw!("(now() at time zone 'utc')")
}

/// Oggi in Italia: il default delle date di inizio validità.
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
/// col nome di PostgreSQL `{tabella}_tenant_id_{colonna}_fkey`.
fn rif(table: &mut Blueprint, tabella: &str, colonna: &str, verso: &str, a_cascata: bool) {
    let fk = table
        .foreign(["tenant_id", colonna])
        .references(verso, ["tenant_id", "id"])
        .name(format!("{tabella}_tenant_id_{colonna}_fkey"));
    if a_cascata {
        fk.cascade_on_delete();
    }
}

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Anagrafica unica (docs/superpowers/specs/2026-12-10-anagrafica-unica-design.md): il soggetto
    // comune di persone e organizzazioni, con lo stesso id. Per ora una copia tenuta dai trigger
    // `sync_party` qui sotto; i collegamenti «l'una o l'altra» passeranno a `party_id` per fasi.
    tx.schema()
        .create("party", |table| {
            ente(table, "party");
            table.uuid("id");
            table.text("kind");
            // «Rossi Mario» o «Comune di Sona», per elenchi e ricerca
            table.text("display_name");
            table.text("tax_code").nullable();
            table.text("email").nullable();
            table.text("phone").nullable();
            table.timestamp("created_at").default(adesso());
            table.timestamp("archived_at").nullable();
            table.timestamp("deleted_at").nullable();
            table.primary(["tenant_id", "id"]);
            // la chiave dei dettagli: una persona non può essere un'organizzazione e viceversa
            table
                .unique(["tenant_id", "id", "kind"])
                .name("party_tenant_id_id_kind_key");
            table.check(
                "party_kind_check",
                db::raw!("kind in ('person', 'organization')"),
            );
        })
        .await?;
    // ricerca per somiglianza sul nome, persone e organizzazioni insieme
    tx.query("create index party_display_name_trgm on party using gin (display_name gin_trgm_ops)")
        .statement()
        .await?;
    tx.query("create index party_kind on party (tenant_id, kind)")
        .statement()
        .await?;

    tx.schema()
        .create("person", |table| {
            ente(table, "person");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("first_name");
            table.text("last_name");
            table.date("birth_date").nullable();
            // solo ai fini del codice fiscale
            table.text("sex").nullable();
            // facoltativo: persone straniere senza CF
            table.text("tax_code").nullable();
            table.text("birth_place").nullable();
            table.char("birth_country").length(2).nullable();
            table.char("citizenship").length(2).nullable();
            table.text("email").nullable();
            // E.164
            table.text("phone").nullable();
            table.text("street").nullable();
            table.text("postal_code").nullable();
            table.text("city").nullable();
            table.text("province").nullable();
            table.char("country").length(2).default("IT");
            table.text("preferred_locale").nullable();
            table.timestamp("created_at").default(adesso());
            table.timestamp("archived_at").nullable();
            // ── Cestino: le persone eliminate restano ripristinabili per 30 giorni ──
            table.timestamp("deleted_at").nullable();
            table.uuid("deleted_by_account_id").nullable();
            table.uuid("merged_into_person_id").nullable();
            table.date("deceased_on").nullable();
            // Codice fiscale importato che non supera il controllo: si tiene com'è, da sistemare a mano.
            table.text("tax_code_status").default("valid");
            table.jsonb("custom").default("{}");
            table.binary("custom_special_enc").nullable();
            // il tipo del soggetto, sempre «person»: entra nella chiave verso party
            table.text("party_kind").default("person");
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "id", "party_kind"])
                .references("party", ["tenant_id", "id", "kind"])
                .name("person_party_fkey");
            table.check("person_party_kind_check", db::raw!("party_kind = 'person'"));
            rif(table, "person", "deleted_by_account_id", "account", false);
            rif(table, "person", "merged_into_person_id", "person", false);
            table.check("person_sex_check", db::raw!("sex in ('F', 'M')"));
            table.check(
                "person_birth_country_check",
                db::raw!("birth_country ~ '^[A-Z]{{2}}$'"),
            );
            table.check(
                "person_citizenship_check",
                db::raw!("citizenship ~ '^[A-Z]{{2}}$'"),
            );
            table.check(
                "person_phone_check",
                db::raw!("phone ~ '^\\+[1-9][0-9]{{6,14}}$'"),
            );
            table.check(
                "person_country_check",
                db::raw!("country ~ '^[A-Z]{{2}}$'"),
            );
            table.check(
                "person_tax_code_status_check",
                db::raw!("tax_code_status in ('valid', 'to_verify')"),
            );
            table.check(
                "person_tax_code_check",
                db::raw!(
                    "(tax_code ~ '^[A-Z0-9]{{16}}$') or ((tax_code_status = 'to_verify') and (tax_code ~ '^[A-Z0-9]{{1,20}}$'))"
                ),
            );
        })
        .await?;
    // un codice fiscale per persona nell'ente, se c'è
    tx.query("create unique index person_tax_code on person (tenant_id, tax_code) where (tax_code is not null)")
        .statement()
        .await?;
    // ricerca per cognome e nome senza distinguere maiuscole e minuscole
    tx.query(
        "create index person_last_first_name on person (tenant_id, lower(last_name), lower(first_name))",
    )
    .statement()
    .await?;
    // il cestino: solo le persone eliminate
    tx.query(
        "create index person_deleted on person (tenant_id, deleted_at) where (deleted_at is not null)",
    )
    .statement()
    .await?;
    // ricerca per somiglianza sul nome completo (trigrammi)
    tx.query(
        "create index person_name_trgm on person using gin ((((first_name || ' ') || last_name)) gin_trgm_ops)",
    )
    .statement()
    .await?;
    tx.schema()
        .alter("account", |table| {
            rif(table, "account", "person_id", "person", false);
        })
        .await?;

    // Tutela fra persone: esiste anche senza account (iscrizione allo sportello). L'account del
    // tutore vede il minore tramite questa relazione e i suoi permessi (§13.3.1).
    tx.schema()
        .create("guardianship", |table| {
            ente(table, "guardianship");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("guardian_id");
            table.uuid("ward_id");
            table.text("kind").default("parent");
            table.boolean("can_view").default(true);
            table.boolean("can_enroll").default(true);
            table.boolean("can_pay").default(true);
            table.boolean("receives_communications").default(true);
            table.date("valid_from").default(oggi());
            // chiusa a 18 anni o da una limitazione della segreteria
            table.date("valid_to").nullable();
            table.text("restriction_note").nullable();
            // Può firmare e accettare per il minore; falso per i tutori con limitazioni (es. revoca),
            // che non contano per le firme richieste.
            table.boolean("can_sign").default(true);
            table.text("end_reason").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "guardianship", "guardian_id", "person", false);
            rif(table, "guardianship", "ward_id", "person", false);
            table.check(
                "guardianship_kind_check",
                db::raw!("kind in ('parent', 'legal_guardian', 'other')"),
            );
            table.check(
                "guardianship_check",
                db::raw!("guardian_id <> ward_id"),
            );
            table.check(
                "guardianship_check1",
                db::raw!("(valid_to is null) or (valid_to >= valid_from)"),
            );
            table.check(
                "guardianship_end_reason_check",
                db::raw!("end_reason in ('majority', 'restriction', 'death', 'other')"),
            );
            table.check(
                "guardianship_end_reason",
                db::raw!("(valid_to is null) = (end_reason is null)"),
            );
        })
        .await?;
    // una sola tutela aperta per coppia tutore-minore
    tx.query(
        "create unique index guardianship_active on guardianship (tenant_id, guardian_id, ward_id) where (valid_to is null)",
    )
    .statement()
    .await?;
    tx.schema()
        .alter("guardianship", |table| {
            table
                .index(["tenant_id", "ward_id"])
                .name("guardianship_ward");
        })
        .await?;

    // ── Note datate della persona ──
    tx.schema()
        .create("person_note", |table| {
            ente(table, "person_note");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.uuid("author_account_id").nullable();
            table.text("body");
            // staff: chi vede la persona; author: solo chi l'ha scritta (`role` arriva con i ruoli per ambito)
            table.text("visibility").default("staff");
            table.boolean("pinned").default(false);
            table.timestamp("created_at").default(adesso());
            table.timestamp("updated_at").nullable();
            table.uuid("role_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "person_note", "person_id", "person", true);
            rif(table, "person_note", "role_id", "role", false);
            table.check(
                "person_note_body_check",
                db::raw!("length(trim(both from body)) > 0"),
            );
            table.check(
                "person_note_visibility_check",
                db::raw!(
                    "(visibility in ('staff', 'author', 'role')) and ((visibility = 'role') = (role_id is not null))"
                ),
            );
        })
        .await?;
    // se l'account sparisce la nota resta, senza autore (la colonna del tenant non si azzera)
    tx.query(
        "alter table person_note add constraint person_note_tenant_id_author_account_id_fkey foreign key (tenant_id, author_account_id) references account (tenant_id, id) on delete set null (author_account_id)",
    )
    .statement()
    .await?;
    // le note di una persona, le più recenti prima
    tx.query("create index person_note_person on person_note (tenant_id, person_id, created_at desc)")
        .statement()
        .await?;

    tx.schema()
        .create("person_merge", |table| {
            ente(table, "person_merge");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("kept_person_id");
            table.uuid("merged_person_id");
            table.jsonb("resolution");
            table.uuid("operation_id");
            table.uuid("merged_by_account_id").nullable();
            table.timestamp("merged_at").default(adesso());
            table.timestamp("undo_until");
            table.timestamp("undone_at").nullable();
            table.uuid("undone_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "person_merge", "kept_person_id", "person", false);
            rif(table, "person_merge", "merged_person_id", "person", false);
        })
        .await?;

    // Coppie segnalate come "non sono la stessa persona": escluse dai possibili doppioni.
    tx.schema()
        .create("person_not_duplicate", |table| {
            ente(table, "person_not_duplicate");
            table.uuid("person_id");
            table.uuid("other_person_id");
            table.uuid("by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "person_id", "other_person_id"]);
            rif(table, "person_not_duplicate", "person_id", "person", true);
            rif(table, "person_not_duplicate", "other_person_id", "person", true);
            table.check(
                "person_not_duplicate_check",
                db::raw!("person_id < other_person_id"),
            );
        })
        .await?;

    tx.schema()
        .create("relationship_type", |table| {
            ente(table, "relationship_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.small_integer("min_age").nullable();
            // sotto questa età serve l'autorizzazione di un tutore che può firmare
            table.small_integer("guardian_consent_under").nullable();
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("relationship_type_tenant_id_code_key");
            table.check("relationship_type_code_check", codice());
            table.check(
                "relationship_type_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "relationship_type_min_age_check",
                db::raw!("(min_age >= 0) and (min_age <= 120)"),
            );
            table.check(
                "relationship_type_guardian_consent_under_check",
                db::raw!("(guardian_consent_under >= 0) and (guardian_consent_under <= 18)"),
            );
        })
        .await?;

    tx.schema()
        .create("person_relationship", |table| {
            ente(table, "person_relationship");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("relationship_type_id");
            table.uuid("person_id");
            table.uuid("section_id").nullable();
            table.date("valid_from").default(oggi());
            table.date("valid_to").nullable();
            // tutore che ha autorizzato un minore, e quando
            table.uuid("guardian_consent_person_id").nullable();
            table.timestamp("guardian_consent_at").nullable();
            table.text("note").nullable();
            table.jsonb("custom").default("{}");
            table.primary(["tenant_id", "id"]);
            rif(table, "person_relationship", "relationship_type_id", "relationship_type", false);
            rif(table, "person_relationship", "person_id", "person", false);
            rif(table, "person_relationship", "section_id", "section", false);
            rif(table, "person_relationship", "guardian_consent_person_id", "person", false);
            table.check(
                "person_relationship_custom_check",
                db::raw!("jsonb_typeof(custom) = 'object'"),
            );
            table.check(
                "person_relationship_check",
                db::raw!("(valid_to is null) or (valid_to >= valid_from)"),
            );
            table
                .index(["tenant_id", "person_id"])
                .name("person_relationship_person");
        })
        .await?;

    tx.schema()
        .create("organization", |table| {
            ente(table, "organization");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("name");
            // Comune, azienda, parrocchia, associazione… (diventerà un elenco di opzioni in F2)
            table.text("kind").nullable();
            table.text("tax_code").nullable();
            table.text("vat_number").nullable();
            table.text("sdi_code").nullable();
            table.text("pec").nullable();
            table.text("email").nullable();
            table.text("phone").nullable();
            table.text("address").nullable();
            table.jsonb("custom").default("{}");
            table.timestamp("created_at").default(adesso());
            table.binary("custom_special_enc").nullable();
            // il tipo del soggetto, sempre «organization» (`kind` è il tipo di organizzazione)
            table.text("party_kind").default("organization");
            table.primary(["tenant_id", "id"]);
            table
                .foreign(["tenant_id", "id", "party_kind"])
                .references("party", ["tenant_id", "id", "kind"])
                .name("organization_party_fkey");
            table.check(
                "organization_party_kind_check",
                db::raw!("party_kind = 'organization'"),
            );
            table.check(
                "organization_name_check",
                db::raw!("length(trim(both from name)) > 0"),
            );
        })
        .await?;
    // ricerca per nome senza distinguere maiuscole e minuscole
    tx.query("create index organization_name on organization (tenant_id, lower(name))")
        .statement()
        .await?;

    // SQL: le funzioni e i trigger che tengono `party` allineato a persone e organizzazioni. Prima
    // dell'inserimento creano il soggetto (la chiave lo vuole già lì); dopo la cancellazione lo
    // tolgono. Il nome `sync_party` viene dopo `reach_new_person`, così la persona nuova è già
    // alla portata quando si scrive il suo soggetto.
    tx.query(
        r#"create function sync_party_from_person() returns trigger
    language plpgsql
    as $$
begin
    if tg_op = 'DELETE' then
        delete from party where tenant_id = old.tenant_id and id = old.id;
        return old;
    elsif tg_op = 'INSERT' then
        insert into party (tenant_id, id, kind, display_name, tax_code, email, phone, created_at,
                           archived_at, deleted_at)
        values (new.tenant_id, new.id, 'person', new.last_name || ' ' || new.first_name,
                new.tax_code, new.email, new.phone, new.created_at, new.archived_at, new.deleted_at);
    else
        update party set display_name = new.last_name || ' ' || new.first_name,
                         tax_code = new.tax_code, email = new.email, phone = new.phone,
                         archived_at = new.archived_at, deleted_at = new.deleted_at
        where tenant_id = new.tenant_id and id = new.id;
    end if;
    return new;
end $$;"#,
    )
    .statement()
    .await?;
    tx.query(
        r#"create function sync_party_from_organization() returns trigger
    language plpgsql
    as $$
begin
    if tg_op = 'DELETE' then
        delete from party where tenant_id = old.tenant_id and id = old.id;
        return old;
    elsif tg_op = 'INSERT' then
        insert into party (tenant_id, id, kind, display_name, tax_code, email, phone, created_at)
        values (new.tenant_id, new.id, 'organization', new.name, new.tax_code, new.email,
                new.phone, new.created_at);
    else
        update party set display_name = new.name, tax_code = new.tax_code, email = new.email,
                         phone = new.phone
        where tenant_id = new.tenant_id and id = new.id;
    end if;
    return new;
end $$;"#,
    )
    .statement()
    .await?;
    tx.query(
        "create trigger sync_party before insert or update on person for each row execute function sync_party_from_person()",
    )
    .statement()
    .await?;
    tx.query(
        "create trigger sync_party_deleted after delete on person for each row execute function sync_party_from_person()",
    )
    .statement()
    .await?;
    tx.query(
        "create trigger sync_party before insert or update on organization for each row execute function sync_party_from_organization()",
    )
    .statement()
    .await?;
    tx.query(
        "create trigger sync_party_deleted after delete on organization for each row execute function sync_party_from_organization()",
    )
    .statement()
    .await?;

    tx.schema()
        .create("relation_type", |table| {
            ente(table, "relation_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.text("target");
            // chi sta dal lato di partenza: una persona (person_relation) o un'organizzazione (organization_relation)
            table.text("source").default("person");
            table.boolean("requires_document").default(false);
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("relation_type_tenant_id_code_key");
            table.check("relation_type_code_check", codice());
            table.check(
                "relation_type_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "relation_type_target_check",
                db::raw!("target in ('person', 'organization')"),
            );
            table.check(
                "relation_type_source_check",
                db::raw!("source in ('person', 'organization')"),
            );
        })
        .await?;

    tx.schema()
        .create("person_relation", |table| {
            ente(table, "person_relation");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("relation_type_id");
            table.uuid("person_id");
            table.uuid("related_person_id").nullable();
            table.uuid("related_organization_id").nullable();
            // ruolo nella relazione (es. referente, presidente)
            table.text("role").nullable();
            table.date("valid_from").default(oggi());
            table.date("valid_to").nullable();
            table.text("note").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "person_relation", "relation_type_id", "relation_type", false);
            rif(table, "person_relation", "person_id", "person", false);
            rif(table, "person_relation", "related_person_id", "person", false);
            rif(table, "person_relation", "related_organization_id", "organization", false);
            table.check(
                "person_relation_check",
                db::raw!("num_nonnulls(related_person_id, related_organization_id) = 1"),
            );
            table.check(
                "person_relation_check1",
                db::raw!("related_person_id is distinct from person_id"),
            );
            table.check(
                "person_relation_check2",
                db::raw!("(valid_to is null) or (valid_to >= valid_from)"),
            );
            table
                .index(["tenant_id", "person_id"])
                .name("person_relation_person");
            table
                .index(["tenant_id", "related_person_id"])
                .name("person_relation_related");
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 3), ricavato dalla coppia di colonne, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table person_relation add column related_party_id uuid generated always as (coalesce(related_person_id, related_organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table person_relation add constraint person_relation_tenant_id_related_party_id_fkey foreign key (tenant_id, related_party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index person_relation_related_party_id on person_relation (tenant_id, related_party_id)")
        .statement()
        .await?;

    tx.schema()
        .create("organization_relation", |table| {
            ente(table, "organization_relation");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("relation_type_id");
            table.uuid("organization_id");
            table.uuid("related_organization_id");
            table.text("role").nullable();
            table.date("valid_from").default(oggi());
            table.date("valid_to").nullable();
            table.text("note").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "organization_relation", "relation_type_id", "relation_type", false);
            rif(table, "organization_relation", "organization_id", "organization", false);
            rif(table, "organization_relation", "related_organization_id", "organization", false);
            table.check(
                "organization_relation_check",
                db::raw!("organization_id <> related_organization_id"),
            );
            table.check(
                "organization_relation_check1",
                db::raw!("valid_to is null or valid_to >= valid_from"),
            );
            table
                .index(["tenant_id", "organization_id"])
                .name("organization_relation_organization");
            table
                .index(["tenant_id", "related_organization_id"])
                .name("organization_relation_related");
        })
        .await?;

    // Recapiti di una persona o di un'organizzazione (più per ciascuno, in ordine di `position`)
    tx.schema()
        .create("contact_point", |table| {
            ente(table, "contact_point");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id").nullable();
            table.uuid("organization_id").nullable();
            table.text("kind");
            table.text("value");
            table.text("label").nullable();
            table.integer("position").default(0);
            table.primary(["tenant_id", "id"]);
            rif(table, "contact_point", "person_id", "person", true);
            rif(table, "contact_point", "organization_id", "organization", true);
            table.check(
                "contact_point_kind_check",
                db::raw!("kind in ('email', 'phone', 'pec', 'website', 'social', 'other')"),
            );
            table.check(
                "contact_point_value_check",
                db::raw!("length(trim(value)) > 0"),
            );
            table.check(
                "contact_point_check",
                db::raw!("num_nonnulls(person_id, organization_id) = 1"),
            );
            table
                .index(["tenant_id", "person_id"])
                .name("contact_point_person");
            table
                .index(["tenant_id", "organization_id"])
                .name("contact_point_organization");
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 3), ricavato dalla coppia di colonne, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table contact_point add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table contact_point add constraint contact_point_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index contact_point_party_id on contact_point (tenant_id, party_id)")
        .statement()
        .await?;

    // Storico dei contatti: chi è stato sentito, da chi, con quale mezzo (la FK verso `task` è nella 0008)
    tx.schema()
        .create("contact_log", |table| {
            ente(table, "contact_log");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.date("contacted_on").default(oggi());
            table.uuid("by_person_id").nullable();
            table.text("channel");
            table.text("subject");
            table.text("outcome").nullable();
            table.uuid("task_id").nullable();
            table.uuid("created_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "contact_log", "by_person_id", "person", false);
            table.check(
                "contact_log_subject_check",
                db::raw!("length(trim(subject)) > 0"),
            );
        })
        .await?;
    // i contatti per giorno, i più recenti prima
    tx.query("create index contact_log_day on contact_log (tenant_id, contacted_on desc)")
        .statement()
        .await?;

    tx.schema()
        .create("contact_log_party", |table| {
            ente(table, "contact_log_party");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("contact_log_id");
            table.uuid("person_id").nullable();
            table.uuid("organization_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "contact_log_party", "contact_log_id", "contact_log", true);
            rif(table, "contact_log_party", "person_id", "person", false);
            rif(table, "contact_log_party", "organization_id", "organization", false);
            table.check(
                "contact_log_party_check",
                db::raw!("num_nonnulls(person_id, organization_id) = 1"),
            );
        })
        .await?;
    // SQL: il soggetto (anagrafica unica, fase 3), ricavato dalla coppia di colonne, con la sua
    // chiave verso party; colonna generata, quindi sempre uguale alla coppia.
    tx.query(
        "alter table contact_log_party add column party_id uuid generated always as (coalesce(person_id, organization_id)) stored",
    )
    .statement()
    .await?;
    tx.query(
        "alter table contact_log_party add constraint contact_log_party_tenant_id_party_id_fkey foreign key (tenant_id, party_id) references party (tenant_id, id)",
    )
    .statement()
    .await?;
    tx.query("create index contact_log_party_party_id on contact_log_party (tenant_id, party_id)")
        .statement()
        .await?;
    // ogni persona compare una sola volta in un contatto
    tx.query(
        "create unique index contact_log_party_person on contact_log_party (tenant_id, contact_log_id, person_id) where person_id is not null",
    )
    .statement()
    .await?;
    // ogni organizzazione compare una sola volta in un contatto
    tx.query(
        "create unique index contact_log_party_organization on contact_log_party (tenant_id, contact_log_id, organization_id) where organization_id is not null",
    )
    .statement()
    .await?;

    tx.schema()
        .create("custom_field_group", |table| {
            ente(table, "custom_field_group");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            // per ora le persone; le altre entità con `custom` arrivano con le loro fasi
            table.text("entity").default("person");
            table.jsonb("name_i18n");
            table.integer("sort").default(0);
            table.boolean("active").default(true);
            // vuota = il gruppo vale per i beni di ogni categoria
            table.uuid("asset_category_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("custom_field_group_tenant_id_code_key");
            table.check("custom_field_group_code_check", codice());
            table.check(
                "custom_field_group_entity_check",
                db::raw!("entity in ('person', 'organization', 'relationship', 'asset')"),
            );
            table.check(
                "custom_field_group_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "custom_field_group_check",
                db::raw!("(asset_category_id is null) or (entity = 'asset')"),
            );
        })
        .await?;

    tx.schema()
        .create("custom_field_def", |table| {
            ente(table, "custom_field_def");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("group_id");
            table.text("key");
            table.jsonb("label_i18n");
            table.jsonb("help_i18n").nullable();
            table.text("type");
            table.uuid("option_list_id").nullable();
            table.boolean("required").default(false);
            // common: chi vede la persona; restricted: solo i ruoli indicati; special (art. 9): permesso
            // health_data.read e uno dei ruoli indicati, ogni lettura registrata
            table.text("privacy_class").default("common");
            table.jsonb("read_roles").default("[]");
            table.integer("sort").default(0);
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "key"])
                .name("custom_field_def_tenant_id_key_key");
            rif(table, "custom_field_def", "group_id", "custom_field_group", true);
            table.check(
                "custom_field_def_key_check",
                db::raw!("key ~ '^[a-z][a-z0-9_]*$'"),
            );
            table.check(
                "custom_field_def_label_i18n_check",
                db::raw!("i18n_ok(label_i18n)"),
            );
            table.check(
                "custom_field_def_type_check",
                db::raw!(
                    "type in ('text', 'long_text', 'number', 'date', 'boolean', 'choice', 'multi_choice')"
                ),
            );
            table.check(
                "custom_field_def_privacy_class_check",
                db::raw!("privacy_class in ('common', 'restricted', 'special')"),
            );
            table.check(
                "custom_field_def_read_roles_check",
                db::raw!("jsonb_typeof(read_roles) = 'array'"),
            );
            table.check(
                "custom_field_def_check",
                db::raw!("(type in ('choice', 'multi_choice')) = (option_list_id is not null)"),
            );
        })
        .await?;

    tx.schema()
        .create("option_list", |table| {
            ente(table, "option_list");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("option_list_tenant_id_code_key");
            table.check("option_list_code_check", codice());
            table.check(
                "option_list_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
        })
        .await?;
    tx.schema()
        .alter("custom_field_def", |table| {
            rif(table, "custom_field_def", "option_list_id", "option_list", false);
        })
        .await?;

    tx.schema()
        .create("option_item", |table| {
            ente(table, "option_item");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("option_list_id");
            table.text("code");
            table.jsonb("label_i18n");
            table.integer("sort").default(0);
            table.boolean("active").default(true);
            table.jsonb("attrs").default("{}");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "option_list_id", "code"])
                .name("option_item_tenant_id_option_list_id_code_key");
            rif(table, "option_item", "option_list_id", "option_list", true);
            table.check("option_item_code_check", codice());
            table.check(
                "option_item_label_i18n_check",
                db::raw!("i18n_ok(label_i18n)"),
            );
        })
        .await?;

    tx.schema()
        .create("document_type", |table| {
            ente(table, "document_type");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            table.boolean("has_expiry").default(true);
            // special: il contenuto è un dato sanitario; scadenza e semaforo restano visibili allo staff
            table.text("privacy_class").default("common");
            table.boolean("needs_verification").default(false);
            // avvisi N giorni prima della scadenza (0 = il giorno stesso)
            table.jsonb("reminder_days").default("[30, 15, 0]");
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("document_type_tenant_id_code_key");
            table.check("document_type_code_check", codice());
            table.check(
                "document_type_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "document_type_privacy_class_check",
                db::raw!("privacy_class in ('common', 'special')"),
            );
            table.check(
                "document_type_reminder_days_check",
                db::raw!("jsonb_typeof(reminder_days) = 'array'"),
            );
        })
        .await?;

    // certificati medici (dati sanitari), casellario, patentini…
    tx.schema()
        .create("person_document", |table| {
            ente(table, "person_document");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.date("issued_on").nullable();
            table.date("expires_on").nullable();
            table.text("file_key").nullable();
            table.text("status").default("uploaded");
            table.text("rejection_reason").nullable();
            table.uuid("uploaded_by_account_id").nullable();
            table.uuid("verified_by_account_id").nullable();
            table.timestamp("verified_at").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("document_type_id");
            table.jsonb("attrs").default("{}");
            // al posto del file: un indirizzo https (cartella condivisa, modulo online…)
            table.text("link_url").nullable();
            // la famiglia non lo vede nel portale
            table.boolean("portal_hidden").default(false);
            table.primary(["tenant_id", "id"]);
            rif(table, "person_document", "person_id", "person", false);
            rif(table, "person_document", "uploaded_by_account_id", "account", false);
            rif(table, "person_document", "verified_by_account_id", "account", false);
            rif(table, "person_document", "document_type_id", "document_type", false);
            table.check(
                "person_document_status_check",
                db::raw!("status in ('uploaded', 'verified', 'rejected')"),
            );
            table.check(
                "person_document_check",
                db::raw!("(expires_on is null) or (issued_on is null) or (expires_on >= issued_on)"),
            );
            table.check(
                "person_document_link_check",
                db::raw!("link_url is null or (link_url ~ '^https://[^/?#[:space:]]+' and length(link_url) <= 2048)"),
            );
            table
                .index(["tenant_id", "person_id"])
                .name("person_document_person");
        })
        .await?;
    // le scadenze ancora da seguire: i documenti rifiutati non contano
    tx.query(
        "create index person_document_expiry on person_document (tenant_id, expires_on) where (status <> 'rejected')",
    )
    .statement()
    .await?;

    // avvisi già mandati: uno per documento e per giorno di anticipo
    tx.schema()
        .create("document_reminder", |table| {
            ente(table, "document_reminder");
            table.uuid("person_document_id");
            table.integer("days_before");
            table.timestamp("sent_at").default(adesso());
            table.primary(["tenant_id", "person_document_id", "days_before"]);
            rif(table, "document_reminder", "person_document_id", "person_document", true);
        })
        .await?;

    tx.schema()
        .create("document_template", |table| {
            ente(table, "document_template");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.text("kind");
            table.integer("version");
            table.text("locale").default("it");
            table.text("name");
            table.text("paper").nullable();
            // MiniJinja: corpo della pagina con il suo <style>
            table.text("html");
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.text("guardian_signature_rule").nullable();
            // Campi da compilare all'emissione (4/11/2026): un modello di lettera o di attestato dichiara i dati
            // che non stanno nel gestionale (scuola, classe, dirigente…). Si scrivono quando lo si emette e il
            // testo li usa come `{{ campi.<chiave> }}`. Ogni versione ha i suoi.
            table.jsonb("fields").default("[]");
            table.text("parent_code").nullable();
            table.text("subject").nullable();
            table.text("description").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code", "locale", "version"])
                .name("document_template_tenant_id_code_locale_version_key");
            table.check("document_template_code_check", codice());
            table.check(
                "document_template_kind_check",
                db::raw!(
                    "kind in ('receipt', 'membership_card', 'ticket', 'letter', 'loan', 'certificate', 'tax_summary', 'layout', 'email_layout', 'email')"
                ),
            );
            table.check(
                "document_template_version_check",
                db::raw!("version > 0"),
            );
            table.check("document_template_name_check", db::raw!("name <> ''"));
            table.check(
                "document_template_paper_check",
                db::raw!("paper in ('a4', 'a6', 'cr80')"),
            );
            table.check(
                "document_template_guardian_signature_rule_check",
                db::raw!("guardian_signature_rule in ('one', 'one_with_declaration', 'both')"),
            );
            table.check(
                "document_template_fields_check",
                db::raw!("jsonb_typeof(fields) = 'array'"),
            );
            table.check(
                "document_template_parent_code_check",
                db::raw!("parent_code ~ '^[a-z0-9][a-z0-9_-]*$'"),
            );
            table.check(
                "document_template_paper_or_parent",
                db::raw!(
                    "case when (kind in ('email', 'email_layout')) then (paper is null) else ((paper is not null) or (parent_code is not null)) end"
                ),
            );
            table.check(
                "document_template_subject",
                db::raw!("(kind = 'email') = (subject is not null)"),
            );
        })
        .await?;

    tx.schema()
        .create("issued_document", |table| {
            ente(table, "issued_document");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("document_template_id");
            table.uuid("person_id").nullable();
            // dati con cui è stato composto: il PDF si rifà identico dalla stessa versione del modello
            table.jsonb("data");
            table.text("verification_code");
            table.timestamp("issued_at").default(adesso());
            table.uuid("issued_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "verification_code"])
                .name("issued_document_tenant_id_verification_code_key");
            rif(table, "issued_document", "document_template_id", "document_template", false);
            rif(table, "issued_document", "person_id", "person", false);
            table
                .index(["tenant_id", "person_id"])
                .name("issued_document_tenant_id_person_id_idx");
        })
        .await?;

    tx.schema()
        .create("guardian_signature", |table| {
            ente(table, "guardian_signature");
            table.uuid("id").default(db::raw!("uuidv7()"));
            // il minore e il tutore che firma
            table.uuid("person_id");
            table.uuid("guardian_id");
            table.text("subject_table");
            table.uuid("subject_id");
            // con un solo tutore: dichiara che l'altro è d'accordo
            table.boolean("declaration").default(false);
            table.timestamp("signed_at").default(adesso());
            table
                .uuid("signed_by_account_id")
                .nullable()
                .default(db::raw!("app_setting_uuid('app.account_id')"));
            table.text("channel").default("desk");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "subject_table", "subject_id", "guardian_id"])
                .name("guardian_signature_tenant_id_subject_table_subject_id_guard_key");
            rif(table, "guardian_signature", "person_id", "person", false);
            rif(table, "guardian_signature", "guardian_id", "person", false);
            table.check(
                "guardian_signature_subject_table_check",
                db::raw!("subject_table in ('enrollment', 'notice', 'issued_document')"),
            );
            table.check(
                "guardian_signature_channel_check",
                db::raw!("channel in ('desk', 'online')"),
            );
        })
        .await?;

    // solo inserimenti: una revoca è una nuova riga con granted = false
    tx.schema()
        .create("consent", |table| {
            ente(table, "consent");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.uuid("notice_id");
            table.boolean("granted");
            table.timestamp("recorded_at").default(adesso());
            // il tutore, per i minori
            table.uuid("given_by_account_id").nullable();
            table.text("channel");
            table.text("ip").nullable();
            table.text("user_agent").nullable();
            table.uuid("given_by_person_id").nullable();
            table.boolean("declaration").default(false);
            table.primary(["tenant_id", "id"]);
            rif(table, "consent", "person_id", "person", false);
            rif(table, "consent", "given_by_account_id", "account", false);
            rif(table, "consent", "given_by_person_id", "person", false);
            table.check(
                "consent_channel_check",
                db::raw!("channel in ('online', 'desk', 'paper_import')"),
            );
        })
        .await?;
    // l'ultimo consenso di una persona per informativa viene per primo
    tx.query(
        "create index consent_person on consent (tenant_id, person_id, notice_id, recorded_at desc)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("consistency_check", |table| {
            ente(table, "consistency_check");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.jsonb("name_i18n");
            // contesto della condizione; gli altri (iscrizione, rata, presenza…) arrivano con le loro fasi
            table.text("entity").default("person");
            table.jsonb("condition");
            table.jsonb("params").default("{}");
            table.text("severity").default("warn");
            table.jsonb("enforce_on").default("[]");
            table.jsonb("message_i18n").default("{}");
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("consistency_check_tenant_id_code_key");
            table.check("consistency_check_code_check", codice());
            table.check(
                "consistency_check_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
            table.check(
                "consistency_check_entity_check",
                db::raw!("entity = 'person'"),
            );
            table.check(
                "consistency_check_params_check",
                db::raw!("jsonb_typeof(params) = 'object'"),
            );
            table.check(
                "consistency_check_severity_check",
                db::raw!("severity in ('info', 'warn', 'approval', 'block')"),
            );
            table.check(
                "consistency_check_enforce_on_check",
                db::raw!(
                    "(jsonb_typeof(enforce_on) = 'array') and (enforce_on <@ '[\"enrollment\", \"attendance\", \"booking\", \"payment\", \"refund\", \"register\", \"document\"]'::jsonb)"
                ),
            );
        })
        .await?;

    tx.schema()
        .create("standing_group", |table| {
            ente(table, "standing_group");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.uuid("section_id");
            table.jsonb("name_i18n");
            table.uuid("position_list_id").nullable();
            table.boolean("active").default(true);
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("standing_group_tenant_id_code_key");
            rif(table, "standing_group", "section_id", "section", false);
            rif(table, "standing_group", "position_list_id", "option_list", false);
            table.check("standing_group_code_check", codice());
            table.check(
                "standing_group_name_i18n_check",
                db::raw!("i18n_ok(name_i18n)"),
            );
        })
        .await?;
    tx.schema()
        .alter("role_assignment", |table| {
            rif(table, "role_assignment", "standing_group_id", "standing_group", false);
        })
        .await?;

    tx.schema()
        .create("standing_group_membership", |table| {
            ente(table, "standing_group_membership");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("standing_group_id");
            table.uuid("person_id");
            table.text("position").nullable();
            table.date("valid_from").default(oggi());
            table.date("valid_to").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "standing_group_membership", "standing_group_id", "standing_group", false);
            rif(table, "standing_group_membership", "person_id", "person", false);
            table.check(
                "standing_group_membership_check",
                db::raw!("(valid_to is null) or (valid_to >= valid_from)"),
            );
        })
        .await?;
    // una sola appartenenza aperta per persona e gruppo
    tx.query(
        "create unique index standing_group_membership_current on standing_group_membership (tenant_id, standing_group_id, person_id) where (valid_to is null)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("affiliation_body", |table| {
            ente(table, "affiliation_body");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.text("code");
            table.text("name");
            // FSN, EPS, reti nazionali APS
            table.text("kind");
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "code"])
                .name("affiliation_body_tenant_id_code_key");
            table.check(
                "affiliation_body_kind_check",
                db::raw!("kind in ('fsn', 'dsa', 'eps', 'national_network', 'other')"),
            );
        })
        .await?;

    tx.schema()
        .create("document_request", |table| {
            ente(table, "document_request");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("person_id");
            table.uuid("enrollment_id").nullable();
            // l'attestato di frequenza di un'iscrizione, o il riepilogo per il 730 di un anno
            table.text("kind").default("attendance_certificate");
            table.small_integer("year").nullable();
            table.text("purpose").nullable();
            table.text("status").default("requested");
            table.text("rejection_reason").nullable();
            table.uuid("issued_document_id").nullable();
            table.uuid("requested_by_account_id");
            table.uuid("decided_by_account_id").nullable();
            table.timestamp("decided_at").nullable();
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            rif(table, "document_request", "person_id", "person", false);
            rif(table, "document_request", "issued_document_id", "issued_document", false);
            rif(table, "document_request", "requested_by_account_id", "account", false);
            rif(table, "document_request", "decided_by_account_id", "account", false);
            table.check(
                "document_request_kind_check",
                db::raw!("kind in ('attendance_certificate', 'tax_summary')"),
            );
            table.check(
                "document_request_status_check",
                db::raw!("status in ('requested', 'approved', 'rejected')"),
            );
            table.check(
                "document_request_check",
                db::raw!("(status <> 'rejected') or (rejection_reason is not null)"),
            );
            table.check(
                "document_request_year",
                db::raw!("(kind = 'tax_summary') = (year is not null)"),
            );
            table.check(
                "document_request_check1",
                db::raw!("(status <> 'approved') or (issued_document_id is not null)"),
            );
        })
        .await?;
    // una sola richiesta uguale (anche nello scopo) in attesa: la seconda, un doppio clic o una ripetizione, è rifiutata
    tx.query(
        "create unique index document_request_pending on document_request (tenant_id, person_id, kind, coalesce(enrollment_id, '00000000-0000-0000-0000-000000000000'::uuid), coalesce(year, 0), coalesce(purpose, '')) where (status = 'requested')",
    )
    .statement()
    .await?;
    // le richieste da evadere, per data
    tx.query(
        "create index document_request_open on document_request (tenant_id, created_at) where (status = 'requested')",
    )
    .statement()
    .await?;

    // Unisce due persone: sposta i riferimenti del doppione su chi resta (SQL: il builder non crea funzioni).
    // Il corpo sta a sinistra: PostgreSQL ne conserva il testo e lo schema deve restare identico.
    tx.query(
        r#"create function merge_person_refs(kept uuid, merged uuid) returns void
    language plpgsql security definer set search_path = public, pg_temp
    as $$
declare
    fk record;
    r record;
begin
    if exists (select 1 from account where person_id = kept)
       and exists (select 1 from account where person_id = merged) then
        raise exception using errcode = 'P0001', message = 'merge.both_accounts';
    end if;
    update guardianship g set valid_to = greatest((now() at time zone 'Europe/Rome')::date, g.valid_from), end_reason = 'other'
     where g.valid_to is null
       and ((g.guardian_id = merged and (g.ward_id = kept or exists (
                 select 1 from guardianship k where k.valid_to is null and k.guardian_id = kept and k.ward_id = g.ward_id)))
         or (g.ward_id = merged and (g.guardian_id = kept or exists (
                 select 1 from guardianship k where k.valid_to is null and k.ward_id = kept and k.guardian_id = g.guardian_id))));
    update standing_group_membership g set valid_to = greatest((now() at time zone 'Europe/Rome')::date, g.valid_from)
     where g.person_id = merged and g.valid_to is null
       and exists (select 1 from standing_group_membership k where k.person_id = kept and k.valid_to is null
                     and k.standing_group_id = g.standing_group_id);
    update enrollment e set status = 'withdrawn', withdrawn_at = (now() at time zone 'utc'), withdrawal_reason = 'merge', ended_on = (now() at time zone 'Europe/Rome')::date
     where e.person_id = merged and e.status not in ('withdrawn', 'transferred', 'rejected')
       and exists (select 1 from enrollment k where k.person_id = kept and k.offer_id = e.offer_id
                     and k.status not in ('withdrawn', 'transferred', 'rejected'));
    update membership m set ended_on = greatest((now() at time zone 'Europe/Rome')::date, m.admitted_on), end_reason = 'merge'
     where m.person_id = merged and m.ended_on is null
       and exists (select 1 from membership k where k.person_id = kept and k.ended_on is null
                     and k.legal_entity_id = m.legal_entity_id);
    -- un conto credito per entità: i movimenti del doppione passano al conto di chi resta
    update prepaid_entry e set prepaid_account_id = k.id
      from prepaid_account m join prepaid_account k on k.tenant_id = m.tenant_id and k.person_id = kept
                                                   and k.legal_entity_id = m.legal_entity_id
     where m.person_id = merged and e.tenant_id = m.tenant_id and e.prepaid_account_id = m.id;
    delete from prepaid_account m
     where m.person_id = merged
       and exists (select 1 from prepaid_account k where k.person_id = kept and k.legal_entity_id = m.legal_entity_id);
    -- Riga per riga: dove chi resta ha già la stessa riga (presenza alla stessa lezione, preferenza
    -- della stessa categoria, convocazione alla stessa adunanza…) quella del doppione si toglie.
    for fk in
        select c.conrelid::regclass::text as tab, a.attname as col
        from pg_constraint c
        join pg_attribute a on a.attrelid = c.conrelid and a.attnum = c.conkey[2]
        where c.contype = 'f' and c.confrelid = 'person'::regclass and array_length(c.conkey, 1) = 2
          and c.conrelid::regclass::text not in ('message', 'person', 'person_merge', 'person_not_duplicate')
    loop
        for r in execute format('select ctid from %I where %I = $1', fk.tab, fk.col) using merged loop
            begin
                execute format('update %I set %I = $1 where ctid = $2', fk.tab, fk.col) using kept, r.ctid;
            exception when unique_violation then
                execute format('delete from %I where ctid = $1', fk.tab) using r.ctid;
            end;
        end loop;
    end loop;
end $$"#,
    )
    .statement()
    .await?;

    // Le versioni dei modelli non si modificano (salvo la descrizione): se ne pubblica una nuova.
    tx.query(
        r#"create function document_template_frozen() returns trigger
    language plpgsql
    as $$
begin
    if (to_jsonb(new) - 'description') is distinct from (to_jsonb(old) - 'description') then
        raise exception 'una versione del modello non si modifica: se ne pubblica una nuova'
            using errcode = 'check_violation';
    end if;
    return new;
end $$"#,
    )
    .statement()
    .await?;
    // il trigger che lo impone
    tx.query(
        "create trigger frozen before update on document_template for each row execute function document_template_frozen()",
    )
    .statement()
    .await?;
    Ok(())
}
