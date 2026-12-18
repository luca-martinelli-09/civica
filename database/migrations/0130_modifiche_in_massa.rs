//! Le modifiche in massa (`bulk_change`): anteprima sugli id fissati, esecuzione e annullo, con i
//! valori di prima di ogni record. Le chiavi delle richieste in blocco dell'MCP
//! (`mcp_call_key`), perché un nuovo tentativo non ripeta una scrittura già riuscita.
//! Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("bulk_change").await? {
        tx.schema()
            .create("bulk_change", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("bulk_change_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("account_id");
                table.text("entity");
                table.text("action");
                table.jsonb("payload");
                // [{id, label, before, after, outcome, reason}]
                table.jsonb("items");
                table.text("status").default("preview");
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.timestamp("expires_at");
                table.timestamp("applied_at").nullable();
                table.timestamp("undone_at").nullable();
                table.primary(["tenant_id", "id"]);
                table.check(
                    "bulk_change_status_check",
                    db::raw!("status in ('preview', 'applied', 'undone')"),
                );
                table.check(
                    "bulk_change_entity_check",
                    db::raw!("entity in ('memberships', 'persons')"),
                );
                table
                    .index(["tenant_id", "created_at"])
                    .name("bulk_change_created");
            })
            .await?;
    }
    if !tx.schema().has_table("mcp_call_key").await? {
        tx.schema()
            .create("mcp_call_key", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("mcp_call_key_tenant_id_fkey");
                table.uuid("account_id");
                table.text("key");
                // assente = in corso
                table.integer("status").nullable();
                table.jsonb("response").nullable();
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "account_id", "key"]);
                table.check(
                    "mcp_call_key_key_check",
                    db::raw!("length(key) between 1 and 200"),
                );
            })
            .await?;
    }
    // SQL: RLS, audit delle modifiche in massa (un solo id per tutto il blocco) e permessi
    tx.query(
        r#"alter table bulk_change enable row level security;
         alter table bulk_change force row level security;
         drop policy if exists tenant_isolation on bulk_change;
         create policy tenant_isolation on bulk_change using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on bulk_change;
         create trigger audit after insert or delete or update on bulk_change for each row execute function audit_row();
         grant select, insert, update on bulk_change to app_user;
         alter table mcp_call_key enable row level security;
         alter table mcp_call_key force row level security;
         drop policy if exists tenant_isolation on mcp_call_key;
         create policy tenant_isolation on mcp_call_key using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         grant select, insert, update, delete on mcp_call_key to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
