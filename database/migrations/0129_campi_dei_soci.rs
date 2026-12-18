//! I gruppi di campi personalizzati possono valere per i soci (`membership.custom`).
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("custom_field_group", |table| {
            table.drop_check("custom_field_group_entity_check");
            table.check(
                "custom_field_group_entity_check",
                db::raw!("entity in ('person', 'organization', 'party', 'relationship', 'asset', 'membership')"),
            );
        })
        .await?;
    Ok(())
}
