//! Migrazione in SQL: lo schema di quest'area sta in `0008_organi_e_staff.sql`, eseguito così com'è.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0008_organi_e_staff.sql")).unprepared().await?;
    Ok(())
}
