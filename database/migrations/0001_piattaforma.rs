//! Migrazione in SQL: lo schema di quest'area sta in `0001_piattaforma.sql`, eseguito così com'è.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0001_piattaforma.sql")).unprepared().await?;
    Ok(())
}
