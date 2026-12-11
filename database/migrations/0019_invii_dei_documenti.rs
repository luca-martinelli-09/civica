//! Invii dei documenti per email: fatture, note di credito e preventivi emessi partono col PDF
//! allegato e ogni invio resta registrato (quando, a chi, chi l'ha mandato), con l'audit che lo
//! porta nel registro delle modifiche del destinatario. Si può rilanciare: la tabella si crea se
//! manca, policy e trigger si ricreano uguali.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("document_email").await? {
        tx.schema()
            .create("document_email", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("document_email_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("fiscal_document_id").nullable();
                table.uuid("estimate_id").nullable();
                // il soggetto destinatario, per il suo registro delle modifiche
                table.uuid("party_id").nullable();
                // «Fattura 2026/0001»: il documento come lo legge chi guarda il registro
                table.text("document");
                table.text("recipient");
                table.text("subject");
                table.uuid("message_id").nullable();
                table.uuid("sent_by_account_id").nullable();
                table
                    .timestamp("sent_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                for (column, to) in [
                    ("fiscal_document_id", "fiscal_document"),
                    ("estimate_id", "estimate"),
                    ("party_id", "party"),
                    ("message_id", "message"),
                    ("sent_by_account_id", "account"),
                ] {
                    table
                        .foreign(["tenant_id", column])
                        .references(to, ["tenant_id", "id"])
                        .name(format!("document_email_tenant_id_{column}_fkey"));
                }
                table.check(
                    "document_email_document_check",
                    db::raw!("num_nonnulls(fiscal_document_id, estimate_id) = 1"),
                );
                table
                    .index(["tenant_id", "fiscal_document_id"])
                    .name("document_email_fiscal_document");
                table
                    .index(["tenant_id", "estimate_id"])
                    .name("document_email_estimate");
            })
            .await?;
    }
    // SQL: RLS dell'ente, trigger d'audit e permessi di app_user (solo inserimenti: è uno storico)
    tx.query(
        "alter table document_email enable row level security;
         alter table document_email force row level security;
         drop policy if exists tenant_isolation on document_email;
         create policy tenant_isolation on document_email
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on document_email;
         create trigger audit after insert or delete or update on document_email
             for each row execute function audit_row();
         grant select, insert on document_email to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}
