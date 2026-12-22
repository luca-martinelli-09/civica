//! La tessera in Google Wallet, per entità giuridica: l'aspetto scelto dall'ente (`design`, vedi
//! `actions::google_wallet::Design`), l'immagine grande e, se l'entità ha un suo emittente, il suo
//! ID e la chiave dell'account di servizio, cifrata. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("wallet_pass").await? {
        tx.schema()
            .create("wallet_pass", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("wallet_pass_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("legal_entity_id");
                table
                    .foreign(["tenant_id", "legal_entity_id"])
                    .references("legal_entity", ["tenant_id", "id"])
                    .cascade_on_delete()
                    .name("wallet_pass_legal_entity_fkey");
                table.jsonb("design").default("{}");
                table.text("hero_sha256").nullable();
                // l'emittente dell'entità: senza, quello della piattaforma
                table.text("issuer_id").nullable();
                table.text("account_email").nullable();
                // la chiave privata dell'account di servizio, cifrata con la chiave dell'ente
                table.binary("secret_enc").nullable();
                table
                    .timestamp("updated_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table
                    .unique(["tenant_id", "legal_entity_id"])
                    .name("wallet_pass_entity_key");
                table
                    .check(
                        "wallet_pass_issuer_check",
                        db::raw!(
                            "(issuer_id is null) = (account_email is null) and (issuer_id is null) = (secret_enc is null)"
                        ),
                    );
            })
            .await?;
    }
    // SQL: RLS, trigger d'audit (nasconde `secret_enc`) e permessi di app_user come per ogni tabella
    // dell'ente; `if exists` per poterla rilanciare
    tx.query(
        r#"alter table wallet_pass enable row level security;
         alter table wallet_pass force row level security;
         drop policy if exists tenant_isolation on wallet_pass;
         create policy tenant_isolation on wallet_pass
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on wallet_pass;
         create trigger audit after insert or delete or update on wallet_pass
             for each row execute function audit_row();
         grant select, insert, update, delete on wallet_pass to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
