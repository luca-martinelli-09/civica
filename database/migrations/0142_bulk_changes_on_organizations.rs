//! Le modifiche in massa anche sulle organizzazioni (i campi aggiuntivi).
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: il vincolo di controllo si sostituisce, lo schema builder non lo modifica
    tx.query(
        r#"alter table bulk_change drop constraint bulk_change_entity_check;
         alter table bulk_change add constraint bulk_change_entity_check
             check (entity in ('memberships', 'persons', 'organizations'));"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
