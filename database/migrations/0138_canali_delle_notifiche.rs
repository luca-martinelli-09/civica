//! I canali delle notifiche di ogni persona (email e Telegram, accesi o spenti, con l'id Telegram) e
//! il bot Telegram dell'ente, al posto di quello della piattaforma. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("notification_channel").await? {
        // senza riga l'email è accesa e Telegram spento
        tx.schema()
            .create("notification_channel", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("notification_channel_tenant_id_fkey");
                table.uuid("person_id");
                table.text("channel");
                table.boolean("enabled");
                // l'id numerico della chat Telegram della persona
                table.text("address").nullable();
                table
                    .timestamp("updated_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "person_id", "channel"]);
                table
                    .foreign(["tenant_id", "person_id"])
                    .references("person", ["tenant_id", "id"])
                    .name("notification_channel_tenant_id_person_id_fkey")
                    .cascade_on_delete();
                table.check(
                    "notification_channel_check",
                    db::raw!(
                        "channel = 'email' and address is null
                         or channel = 'telegram' and (address is null or address ~ '^-?[0-9]+$' and length(address) <= 21)"
                    ),
                );
            })
            .await?;
    }
    if !tx.schema().has_table("telegram_bot").await? {
        tx.schema()
            .create("telegram_bot", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("telegram_bot_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.text("username");
                // il token del bot, cifrato con la chiave dell'ente
                table.binary("secret_enc");
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table.unique(["tenant_id"]).name("telegram_bot_key");
            })
            .await?;
    }
    // SQL: RLS, trigger d'audit (nasconde `secret_enc`) e permessi di app_user come per ogni tabella
    // dell'ente; `if exists` per poterla rilanciare
    tx.query(
        r#"alter table notification_channel enable row level security;
         alter table notification_channel force row level security;
         drop policy if exists tenant_isolation on notification_channel;
         create policy tenant_isolation on notification_channel
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on notification_channel;
         create trigger audit after insert or delete or update on notification_channel
             for each row execute function audit_row();
         grant select, insert, update, delete on notification_channel to app_user;
         alter table telegram_bot enable row level security;
         alter table telegram_bot force row level security;
         drop policy if exists tenant_isolation on telegram_bot;
         create policy tenant_isolation on telegram_bot
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on telegram_bot;
         create trigger audit after insert or delete or update on telegram_bot
             for each row execute function audit_row();
         grant select, insert, update, delete on telegram_bot to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
