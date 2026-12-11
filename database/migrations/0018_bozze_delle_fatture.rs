//! Bozze delle fatture: una fattura nasce in bozza, senza numero né data, modificabile ed
//! eliminabile; all'emissione diventa un documento fiscale (con lo stesso id) e la bozza sparisce.
//! Le fatture già emesse sono documenti fiscali e restano come sono. Si può rilanciare: la tabella
//! si crea se manca, policy e trigger si ricreano uguali.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("invoice_draft").await? {
        tx.schema()
            .create("invoice_draft", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("invoice_draft_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("legal_entity_id");
                table.uuid("organization_id").nullable();
                table.uuid("person_id").nullable();
                table.jsonb("lines");
                table.text("tax_regime").nullable();
                table.big_integer("total_cents");
                table.uuid("created_by_account_id").nullable();
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table
                    .timestamp("updated_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                for (column, to) in [
                    ("legal_entity_id", "legal_entity"),
                    ("organization_id", "organization"),
                    ("person_id", "person"),
                    ("created_by_account_id", "account"),
                ] {
                    table
                        .foreign(["tenant_id", column])
                        .references(to, ["tenant_id", "id"])
                        .name(format!("invoice_draft_tenant_id_{column}_fkey"));
                }
                table.check(
                    "invoice_draft_party_check",
                    db::raw!("num_nonnulls(person_id, organization_id) = 1"),
                );
            })
            .await?;
    }
    // SQL: RLS dell'ente, trigger d'audit e permessi di app_user, come per ogni tabella dell'ente
    tx.query(
        "alter table invoice_draft enable row level security;
         alter table invoice_draft force row level security;
         drop policy if exists tenant_isolation on invoice_draft;
         create policy tenant_isolation on invoice_draft
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on invoice_draft;
         create trigger audit after insert or delete or update on invoice_draft
             for each row execute function audit_row();
         grant select, insert, update, delete on invoice_draft to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}
