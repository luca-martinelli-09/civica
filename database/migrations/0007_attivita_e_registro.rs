//! Migrazione in SQL: lo schema di quest'area sta in `0007_attivita_e_registro.sql`, eseguito così com'è.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(include_str!("0007_attivita_e_registro.sql")).unprepared().await?;
    Ok(())
}
