//! Migrazione in SQL: lo schema di quest'area sta in `0005_economia.sql`, eseguito così com'è.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0005_economia.sql")).unprepared().await?;
    Ok(())
}
