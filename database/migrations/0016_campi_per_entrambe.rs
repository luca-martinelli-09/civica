//! I gruppi di campi personalizzati possono valere per persone e organizzazioni insieme:
//! `custom_field_group.entity` ammette anche `party`. Si può rilanciare: il vincolo si ricrea uguale.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: cambio di un vincolo di controllo, che lo schema builder non fa
    tx.query(
        "alter table custom_field_group drop constraint if exists custom_field_group_entity_check;
         alter table custom_field_group add constraint custom_field_group_entity_check
             check (entity in ('person', 'organization', 'party', 'relationship', 'asset'))",
    )
    .unprepared()
    .await?;
    Ok(())
}
