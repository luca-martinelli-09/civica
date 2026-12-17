//! Il server di posta e il mittente dell'ente, al posto di quelli dell'installazione. Una riga al
//! più per ente. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("mail_server").await? {
        tx.schema()
            .create("mail_server", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("mail_server_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.text("host");
                table.integer("port");
                table.text("encryption");
                table.text("username").nullable();
                table.binary("secret_enc").nullable();
                table.text("from_address");
                table.text("from_name");
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table.unique(["tenant_id"]).name("mail_server_key");
            })
            .await?;
    }
    // SQL: vincoli, RLS, trigger d'audit (nasconde `secret_enc`) e permessi di app_user come per
    // ogni tabella dell'ente; `if exists` per poterla rilanciare
    tx.query(
        r#"alter table mail_server drop constraint if exists mail_server_check;
         alter table mail_server add constraint mail_server_check
             check (encryption in ('tls', 'starttls', 'none') and port between 1 and 65535
                    and (username is null) = (secret_enc is null));
         alter table mail_server enable row level security;
         alter table mail_server force row level security;
         drop policy if exists tenant_isolation on mail_server;
         create policy tenant_isolation on mail_server
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on mail_server;
         create trigger audit after insert or delete or update on mail_server
             for each row execute function audit_row();
         grant select, insert, update, delete on mail_server to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
