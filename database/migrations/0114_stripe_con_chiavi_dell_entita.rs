//! Stripe con la chiave di ogni entità, come PayPal, e la carta di prova (`card_test`) come metodo
//! a parte. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: vincolo e valore predefinito da allargare; chi aveva la carta accesa tiene anche quella
    // di prova, che si vede solo con `FAKE_PAYMENTS=true`
    tx.query(
        r#"alter table payment_provider_account drop constraint if exists payment_provider_account_check;
         alter table payment_provider_account add constraint payment_provider_account_check
             check (provider in ('stripe', 'paypal') and environment in ('sandbox', 'live'));
         alter table legal_entity alter column payment_methods
             set default '["card", "paypal", "card_test", "cash"]';"#,
    )
    .unprepared()
    .await?;
    // SQL: un ente alla volta, con la RLS che vale anche qui
    tx.query(
        r#"do $$ declare t uuid; begin
         for t in select id from platform.tenant loop
             perform set_config('app.tenant_id', t::text, true);
             update legal_entity set payment_methods = payment_methods || '["card_test"]'
                 where payment_methods @> '["card"]' and not payment_methods @> '["card_test"]';
         end loop;
         perform set_config('app.tenant_id', '', true);
         end $$;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
