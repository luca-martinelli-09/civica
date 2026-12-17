//! Dove arrivano le risposte alle email dell'ente (`Reply-To`), anche senza un server di posta suo;
//! `null` = al mittente. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: `add column if not exists` e permesso per colonna sulla tabella della piattaforma
    tx.query(
        r#"alter table platform.tenant add column if not exists reply_to text;
         grant update (reply_to) on platform.tenant to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
