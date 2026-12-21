//! Lo storico degli stati dei soci si corregge a mano: le correzioni e le eliminazioni finiscono
//! nell'audit (gli inserimenti no, il calcolo della notte ne scrive tanti ed è già storia).
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: trigger dell'audit solo su modifiche ed eliminazioni
    tx.query(
        r#"drop trigger if exists audit on membership_status_change;
         create trigger audit after delete or update on membership_status_change
             for each row execute function audit_row();"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
