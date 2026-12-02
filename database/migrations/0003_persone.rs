//! Migrazione in SQL: lo schema di quest'area sta in `0003_persone.sql`, eseguito così com'è.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0003_persone.sql")).unprepared().await?;
    Ok(())
}
