//! Le stampe in blocco (`document_bundle`): i documenti di più record in un solo PDF, preparato in
//! background. Il file e la riga durano un giorno. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("document_bundle").await? {
        tx.schema()
            .create("document_bundle", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("document_bundle_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("account_id");
                // [{kind, id}], nell'ordine di stampa
                table.jsonb("items");
                table.text("status").default("queued");
                // i record già passati, per l'avanzamento
                table.integer("processed").default(0);
                // [{id, reason}]
                table.jsonb("skipped").default(db::raw!("'[]'::jsonb"));
                table.text("path").nullable();
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table.check(
                    "document_bundle_status_check",
                    db::raw!("status in ('queued', 'done', 'failed')"),
                );
            })
            .await?;
    }
    // SQL: RLS e permessi; niente audit, sono file di passaggio
    tx.query(
        r#"alter table document_bundle enable row level security;
         alter table document_bundle force row level security;
         drop policy if exists tenant_isolation on document_bundle;
         create policy tenant_isolation on document_bundle using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         grant select, insert, update, delete on document_bundle to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
