//! Lezioni e registro, recuperi, assegnazioni, assenze e disponibilità di staff e partecipanti.
//!
//! Le tabelle sono del builder, con i nomi di vincoli e indici di sempre (il codice li riconosce per
//! nome); restano SQL il vincolo di esclusione (`tsrange`) e le chiavi esterne con
//! `on delete set null (colonna)`.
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
        .create("occurrence", |table| {
            ente(table, "occurrence");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("offer_id");
            table.uuid("schedule_id").nullable();
            table.text("origin").default("schedule");
            table.timestamp("starts_at");
            table.timestamp("ends_at");
            table.uuid("staff_person_id").nullable();
            table.uuid("space_id").nullable();
            table.text("state").nullable();
            table.boolean("active").default(true);
            table.uuid("recovers_occurrence_id").nullable();
            // argomento, compiti, nota per la famiglia
            table.jsonb("content").default("{}");
            table.text("private_note").nullable();
            table.timestamp("recorded_at").nullable();
            table.uuid("recorded_by_account_id").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("assignment_id").nullable();
            // Lezioni fuori calendario (4/11/2026): una lezione si registra anche senza un orario dell'offerta o
            // un'assegnazione dell'insegnante (`origin = 'extra'`). Per una lezione individuale l'occorrenza
            // dice di quale iscrizione è, così l'elenco dei presenti è quello giusto.
            table.uuid("enrollment_id").nullable();
            table.uuid("holiday_id").nullable();
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "schedule_id", "starts_at"])
                .name("occurrence_tenant_id_schedule_id_starts_at_key");
            table
                .unique(["tenant_id", "assignment_id", "starts_at"])
                .name("occurrence_tenant_id_assignment_id_starts_at_key");
            rif(table, "occurrence", "offer_id", "offer", false);
            rif(table, "occurrence", "staff_person_id", "person", false);
            rif(table, "occurrence", "space_id", "space", false);
            rif(table, "occurrence", "recovers_occurrence_id", "occurrence", false);
            rif(table, "occurrence", "recorded_by_account_id", "account", false);
            rif(table, "occurrence", "enrollment_id", "enrollment", false);
            table.index(["tenant_id", "starts_at"]).name("occurrence_tenant_id_starts_at_idx");
            table
                .index(["tenant_id", "offer_id", "starts_at"])
                .name("occurrence_tenant_id_offer_id_starts_at_idx");
            table.check("occurrence_origin_check", db::raw!("origin in ('schedule', 'recovery', 'extra')"));
            table.check("occurrence_content_check", db::raw!("jsonb_typeof(content) = 'object'"));
            table.check("occurrence_check", db::raw!("ends_at > starts_at"));
        })
        .await?;
    // un insegnante non fa due lezioni attive nello stesso momento
    tx.query("alter table occurrence add constraint occurrence_tenant_id_staff_person_id_tstzrange_excl exclude using gist (tenant_id with =, staff_person_id with =, tsrange(starts_at, ends_at) with &&) where (((staff_person_id is not null) and active))")
        .statement()
        .await?;
    // se l'orario dell'offerta sparisce, la lezione resta
    tx.query("alter table occurrence add constraint occurrence_tenant_id_schedule_id_fkey foreign key (tenant_id, schedule_id) references offer_schedule (tenant_id, id) on delete set null (schedule_id)")
        .statement()
        .await?;
    // se la festività sparisce, la lezione resta
    tx.query("alter table occurrence add constraint occurrence_tenant_id_holiday_id_fkey foreign key (tenant_id, holiday_id) references holiday (tenant_id, id) on delete set null (holiday_id)")
        .statement()
        .await?;

    tx.schema()
        .create("attendance", |table| {
            ente(table, "attendance");
            table.uuid("occurrence_id");
            table.uuid("person_id");
            table.text("status");
            table.text("note").nullable();
            table.primary(["tenant_id", "occurrence_id", "person_id"]);
            rif(table, "attendance", "occurrence_id", "occurrence", true);
            rif(table, "attendance", "person_id", "person", false);
        })
        .await?;

    tx.schema()
        .create("recovery_credit", |table| {
            ente(table, "recovery_credit");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("enrollment_id");
            table.uuid("source_occurrence_id");
            table.text("reason");
            table.uuid("granted_by_person_id").nullable();
            table.date("expires_on").nullable();
            table.uuid("used_by_occurrence_id").nullable();
            table.text("status").default("open");
            table.timestamp("created_at").default(adesso());
            table.primary(["tenant_id", "id"]);
            table
                .unique(["tenant_id", "source_occurrence_id", "enrollment_id"])
                .name("recovery_credit_tenant_id_source_occurrence_id_enrollment_i_key");
            rif(table, "recovery_credit", "enrollment_id", "enrollment", false);
            rif(table, "recovery_credit", "source_occurrence_id", "occurrence", false);
            rif(table, "recovery_credit", "used_by_occurrence_id", "occurrence", false);
            rif(table, "recovery_credit", "granted_by_person_id", "person", false);
            table
                .index(["tenant_id", "used_by_occurrence_id"])
                .name("recovery_credit_tenant_id_used_by_occurrence_id_idx");
            table.check(
                "recovery_credit_reason_check",
                db::raw!("reason in ('cancelled_by_staff', 'absence_with_notice', 'granted')"),
            );
            table.check(
                "recovery_credit_status_check",
                db::raw!("status in ('open', 'used', 'expired', 'void')"),
            );
            table.check(
                "recovery_credit_check",
                db::raw!("(status = 'used') = (used_by_occurrence_id is not null)"),
            );
        })
        .await?;

    tx.schema()
        .create("assignment", |table| {
            ente(table, "assignment");
            table.uuid("id").default(db::raw!("uuidv7()"));
            table.uuid("enrollment_id");
            table.uuid("staff_person_id");
            table.uuid("space_id").nullable();
            // ora locale Europe/Rome
            table.date_time("dtstart").nullable();
            table.integer("duration_minutes").nullable();
            table.text("rrule").nullable();
            table.date("valid_from");
            table.date("valid_to").nullable();
            table.timestamp("created_at").default(adesso());
            table.uuid("created_by_account_id").nullable();
            table.primary(["tenant_id", "id"]);
            rif(table, "assignment", "enrollment_id", "enrollment", false);
            rif(table, "assignment", "staff_person_id", "person", false);
            rif(table, "assignment", "space_id", "space", false);
            rif(table, "assignment", "created_by_account_id", "account", false);
            table
                .index(["tenant_id", "enrollment_id", "valid_from"])
                .name("assignment_tenant_id_enrollment_id_valid_from_idx");
            table.check("assignment_duration_check", db::raw!("duration_minutes > 0"));
            table.check("assignment_check", db::raw!("(valid_to is null) or (valid_to >= valid_from)"));
            table.check("assignment_check1", db::raw!("(dtstart is null) = (duration_minutes is null)"));
        })
        .await?;
    // se l'assegnazione sparisce, la lezione resta
    tx.query("alter table occurrence add constraint occurrence_tenant_id_assignment_id_fkey foreign key (tenant_id, assignment_id) references assignment (tenant_id, id) on delete set null (assignment_id)")
        .statement()
        .await?;

    tx.schema()
        .create("absence_notice", |table| {
            ente(table, "absence_notice");
            table.uuid("occurrence_id");
            table.uuid("person_id");
            table.timestamp("notified_at").default(adesso());
            table.uuid("account_id").nullable();
            table.text("note").nullable();
            table.primary(["tenant_id", "occurrence_id", "person_id"]);
            rif(table, "absence_notice", "occurrence_id", "occurrence", true);
            rif(table, "absence_notice", "person_id", "person", false);
            rif(table, "absence_notice", "account_id", "account", false);
        })
        .await?;
    Ok(())
}
