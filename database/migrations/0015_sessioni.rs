//! La tabella delle sessioni di Laravel (guardia di sessione), con `user_id` uuid: gli account
//! hanno chiavi uuid. Senza RLS: la sessione dice solo quale account, e l'account si cerca con la
//! RLS dell'ente della richiesta (un cookie di un altro ente non trova nessuno).
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sessions", |table| {
            table.string("id").primary();
            table.uuid("user_id").nullable().index();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.timestamp("last_activity").index();
        })
        .await?;
    tx.query("grant select, insert, update, delete on sessions to app_user")
        .unprepared()
        .await?;
    Ok(())
}
