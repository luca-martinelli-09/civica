//! Le informative pubbliche (`notice_page`): per ente e tipo, un indirizzo scelto dall'ente
//! (`/informative/<slug>`) con la versione in vigore e quelle precedenti, elencato nella pagina
//! trasparenza. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("notice_page").await? {
        tx.schema()
            .create("notice_page", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("notice_page_tenant_id_fkey");
                table.uuid("legal_entity_id");
                table.text("kind");
                table.text("slug");
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "legal_entity_id", "kind"]);
                table
                    .unique(["tenant_id", "slug"])
                    .name("notice_page_tenant_id_slug_key");
                table
                    .foreign(["tenant_id", "legal_entity_id"])
                    .references("legal_entity", ["tenant_id", "id"])
                    .name("notice_page_legal_entity_id_fkey");
                table.check(
                    "notice_page_slug_check",
                    db::raw!("slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and length(slug) <= 80"),
                );
            })
            .await?;
    }
    // SQL: RLS, audit e permessi
    tx.query(
        r#"alter table notice_page enable row level security;
         alter table notice_page force row level security;
         drop policy if exists tenant_isolation on notice_page;
         create policy tenant_isolation on notice_page using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on notice_page;
         create trigger audit after insert or delete or update on notice_page for each row execute function audit_row();
         grant select, insert, update, delete on notice_page to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
