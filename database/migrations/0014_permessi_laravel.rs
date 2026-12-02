//! Migrazione in SQL: i permessi di `app_user` sulle tabelle di Laravel, in `0014_permessi_laravel.sql`.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0014_permessi_laravel.sql")).unprepared().await?;
    Ok(())
}
