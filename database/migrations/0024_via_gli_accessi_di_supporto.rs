//! L'accesso di supporto degli operatori (entrare in un ente come un suo account) è tolto: via la
//! tabella dei suoi accessi. L'audit tiene `operator_id` e l'azione `impersonate` delle righe passate.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().drop_if_exists("platform.support_access").await?;
    Ok(())
}
