//! Avvisi per email a tutti, a una sezione, a un'attività o a un gruppo: il testo, il pubblico e chi
//! l'ha ricevuto (per lo storico e il portale). La categoria `news` si spegne dalle preferenze.
//! Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("announcement").await? {
        tx.schema()
            .create("announcement", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("announcement_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.text("title");
                table.text("body");
                table.text("audience_kind");
                // sezione, attività o gruppo, secondo `audience_kind`: senza chiave esterna
                table.uuid("audience_id").nullable();
                table.integer("people");
                table.integer("emails");
                table.uuid("created_by_account_id").nullable();
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table
                    .foreign(["tenant_id", "created_by_account_id"])
                    .references("account", ["tenant_id", "id"])
                    .name("announcement_created_by_account_id_fkey");
            })
            .await?;
        tx.schema()
            .create("announcement_recipient", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("announcement_recipient_tenant_id_fkey");
                table.uuid("announcement_id");
                table.uuid("person_id");
                table.primary(["tenant_id", "announcement_id", "person_id"]);
                table
                    .foreign(["tenant_id", "announcement_id"])
                    .references("announcement", ["tenant_id", "id"])
                    .name("announcement_recipient_announcement_id_fkey")
                    .cascade_on_delete();
                table
                    .foreign(["tenant_id", "person_id"])
                    .references("person", ["tenant_id", "id"])
                    .name("announcement_recipient_person_id_fkey");
                table
                    .index(["tenant_id", "person_id"])
                    .name("announcement_recipient_person_id_idx");
            })
            .await?;
    }
    // SQL: vincoli rilanciabili, RLS (la portata sui destinatari), audit (non sui destinatari,
    // che sono già lo storico) e permessi; la categoria
    // `news` fra le preferenze
    tx.query(
        r#"alter table announcement drop constraint if exists announcement_audience_check;
         alter table announcement add constraint announcement_audience_check
             check (audience_kind in ('all', 'section', 'offer', 'group')
                    and (audience_kind = 'all') = (audience_id is null));
         alter table announcement enable row level security;
         alter table announcement force row level security;
         drop policy if exists tenant_isolation on announcement;
         create policy tenant_isolation on announcement using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on announcement;
         create trigger audit after insert or delete or update on announcement for each row execute function audit_row();
         alter table announcement_recipient enable row level security;
         alter table announcement_recipient force row level security;
         drop policy if exists tenant_isolation on announcement_recipient;
         create policy tenant_isolation on announcement_recipient using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop policy if exists reach on announcement_recipient;
         create policy reach on announcement_recipient as restrictive using (app_visible(person_id)) with check (app_visible(person_id));
         grant select, insert, update, delete on announcement, announcement_recipient to app_user;
         alter table notification_preference drop constraint if exists notification_preference_category_check;
         alter table notification_preference add constraint notification_preference_category_check
             check (category in ('digest', 'news'));"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
