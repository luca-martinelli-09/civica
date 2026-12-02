//! Migrazione in SQL: lo schema di quest'area sta in `0002_ente_e_accessi.sql`, eseguito così com'è.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0002_ente_e_accessi.sql")).unprepared().await?;
    Ok(())
}
