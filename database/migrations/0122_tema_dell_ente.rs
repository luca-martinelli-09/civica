//! Tema dell'ente per le pagine: tavolozza, colore principale e icona dell'app (`null` = quello
//! predefinito). Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: `add column if not exists` e permesso per colonna sulla tabella della piattaforma
    tx.query(
        r#"alter table platform.tenant add column if not exists theme jsonb;
         grant update (theme) on platform.tenant to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
