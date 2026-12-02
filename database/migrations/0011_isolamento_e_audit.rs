//! Migrazione in SQL: lo schema di quest'area sta in `0011_isolamento_e_audit.sql`, eseguito così com'è.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0011_isolamento_e_audit.sql")).unprepared().await?;
    Ok(())
}
