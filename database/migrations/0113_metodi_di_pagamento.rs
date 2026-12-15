//! Metodi di pagamento: quali sono accesi per ogni entità, quali per la singola offerta (gli spazi
//! li hanno in `booking_rules`), e i conti dei provider con le chiavi dell'entità (PayPal).
//! Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("payment_provider_account").await? {
        tx.schema()
            .create("payment_provider_account", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("payment_provider_account_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("legal_entity_id");
                table.text("provider");
                table.text("environment");
                table.text("client_id");
                table.binary("secret_enc");
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table
                    .unique(["tenant_id", "legal_entity_id", "provider"])
                    .name("payment_provider_account_key");
                table
                    .foreign(["tenant_id", "legal_entity_id"])
                    .references("legal_entity", ["tenant_id", "id"])
                    .name("payment_provider_account_legal_entity_fkey")
                    .cascade_on_delete();
            })
            .await?;
    }
    // SQL: `if not exists` per poterla rilanciare, vincoli su jsonb ed elenchi, RLS, trigger
    // d'audit (nasconde `secret_enc`) e permessi di app_user come per ogni tabella dell'ente.
    // Il bonifico parte spento: mostra l'IBAN a chi paga, lo decide l'ente.
    tx.query(
        r#"alter table payment_provider_account drop constraint if exists payment_provider_account_check;
         alter table payment_provider_account add constraint payment_provider_account_check
             check (provider = 'paypal' and environment in ('sandbox', 'live'));
         alter table payment_provider_account enable row level security;
         alter table payment_provider_account force row level security;
         drop policy if exists tenant_isolation on payment_provider_account;
         create policy tenant_isolation on payment_provider_account
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on payment_provider_account;
         create trigger audit after insert or delete or update on payment_provider_account
             for each row execute function audit_row();
         grant select, insert, update, delete on payment_provider_account to app_user;

         alter table legal_entity add column if not exists payment_methods jsonb not null
             default '["card", "paypal", "cash"]';
         alter table legal_entity drop constraint if exists legal_entity_payment_methods_check;
         alter table legal_entity add constraint legal_entity_payment_methods_check
             check (jsonb_typeof(payment_methods) = 'array');
         alter table offer add column if not exists payment_methods jsonb not null default '[]';
         alter table offer drop constraint if exists offer_payment_methods_check;
         alter table offer add constraint offer_payment_methods_check
             check (jsonb_typeof(payment_methods) = 'array');

         alter table payment drop constraint if exists payment_method_check;
         alter table payment add constraint payment_method_check
             check (method in ('card', 'paypal', 'sepa_debit', 'bank_transfer', 'cash', 'pos', 'check', 'voucher', 'credit', 'other'));
         alter table payment drop constraint if exists payment_provider_check;
         alter table payment add constraint payment_provider_check
             check (provider in ('stripe', 'paypal', 'fake'));
         alter table booking drop constraint if exists booking_payment_method_check;
         alter table booking add constraint booking_payment_method_check
             check (payment_method in ('online', 'on_site', 'bank_transfer'));"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
