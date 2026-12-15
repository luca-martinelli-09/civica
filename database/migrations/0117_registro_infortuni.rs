//! Registro infortuni: un evento per riga, con la lezione o l'attività in cui è successo, la polizza
//! e lo stato della denuncia all'assicurazione; gli allegati stanno in `media`.
//! Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("injury").await? {
        tx.schema()
            .create("injury", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("injury_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("person_id");
                table.date("occurred_on");
                // ora locale, se si sa: `18:30`
                table.text("occurred_time").nullable();
                table.uuid("offer_id").nullable();
                table.uuid("occurrence_id").nullable();
                table.text("place").nullable();
                table.text("description");
                table.uuid("insurance_policy_id").nullable();
                // `to_report`, `reported`, `settled`, `rejected`, `not_needed`
                table.text("claim_status").default("to_report");
                table.text("claim_number").nullable();
                table.date("claimed_on").nullable();
                table.text("note").nullable();
                table.uuid("created_by_account_id").nullable();
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                for (column, target) in [
                    ("person_id", "person"),
                    ("offer_id", "offer"),
                    ("insurance_policy_id", "insurance_policy"),
                    ("created_by_account_id", "account"),
                ] {
                    table
                        .foreign(["tenant_id", column])
                        .references(target, ["tenant_id", "id"])
                        .name(format!("injury_{column}_fkey"));
                }
                for column in ["person_id", "offer_id", "occurrence_id", "insurance_policy_id"] {
                    table
                        .index(["tenant_id", column])
                        .name(format!("injury_{column}_idx"));
                }
            })
            .await?;
    }
    // SQL: vincoli rilanciabili, FK con `set null (colonna)` (la lezione può sparire, l'infortunio
    // resta), RLS con la portata sulla persona, audit, allegati, permessi; `audit_forget_person`
    // riscritta per svuotare anche le righe d'audit degli infortuni di chi è anonimizzato
    tx.query(
        r#"alter table injury drop constraint if exists injury_occurrence_id_fkey;
         alter table injury add constraint injury_occurrence_id_fkey foreign key (tenant_id, occurrence_id)
             references occurrence (tenant_id, id) on delete set null (occurrence_id);
         alter table injury drop constraint if exists injury_claim_status_check;
         alter table injury add constraint injury_claim_status_check
             check (claim_status in ('to_report', 'reported', 'settled', 'rejected', 'not_needed'));
         alter table injury drop constraint if exists injury_occurred_time_check;
         alter table injury add constraint injury_occurred_time_check
             check (occurred_time ~ '^([01][0-9]|2[0-3]):[0-5][0-9]$');
         alter table injury enable row level security;
         alter table injury force row level security;
         drop policy if exists tenant_isolation on injury;
         create policy tenant_isolation on injury using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop policy if exists reach on injury;
         create policy reach on injury as restrictive using (app_visible(person_id)) with check (app_visible(person_id));
         drop trigger if exists audit on injury;
         create trigger audit after insert or delete or update on injury for each row execute function audit_row();
         drop trigger if exists media_owner_deleted on injury;
         create trigger media_owner_deleted after delete on injury for each row execute function media_owner_deleted('injury');
         grant select, insert, update, delete on injury to app_user;
         alter table media drop constraint if exists media_collection_check;
         alter table media add constraint media_collection_check
             check ((model_type, collection) in (('person_document', 'file'), ('asset', 'files'), ('expense', 'attachment'),
                    ('task', 'files'), ('project', 'avatar'), ('party', 'photo'), ('injury', 'files')));
         create or replace function audit_forget_person(p uuid, rewritten uuid[] default '{}') returns bigint
    language sql security definer set search_path = public, pg_temp
    as $$
    with forgotten as (
        update audit_log set before = null, after = null
        where (entity = 'person' and entity_id = p)
           or (entity = 'account' and entity_id in (select id from account where person_id = p))
           or (entity = 'contact_log' and p::text in (before ->> 'by_person_id', after ->> 'by_person_id'))
           -- cose da fare riscritte (il nome nel testo), contatti e infortuni cancellati con lei: le righe d'audit portano il testo
           or (entity in ('task', 'contact_log', 'injury') and entity_id = any(rewritten))
           or (entity = 'task' and p::text in (before ->> 'closed_by_person_id', after ->> 'closed_by_person_id'))
           or (entity in ('person_document', 'person_note', 'message', 'unsubscribe_token',
                          'notification_preference', 'person_not_duplicate', 'payee_bank_account',
                          'contact_point', 'contact_log_party', 'task_assignee', 'task_contact')
               and p::text in (before ->> 'person_id', after ->> 'person_id',
                               before ->> 'other_person_id', after ->> 'other_person_id'))
        returning 1
    )
    select count(*) from forgotten
    $$;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
