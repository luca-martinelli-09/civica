//! Campi personalizzati nell'area riservata: ogni campo dice se la famiglia non lo vede
//! (`hidden`, com'erano tutti), lo legge (`read`) o lo cambia (`edit`).
//! Si può rilanciare: la colonna si aggiunge se manca.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_column("custom_field_def", "portal").await? {
        tx.schema()
            .alter("custom_field_def", |table| {
                table.text("portal").default("hidden");
                table.check(
                    "custom_field_def_portal_check",
                    db::raw!("portal in ('hidden', 'read', 'edit')"),
                );
            })
            .await?;
    }
    Ok(())
}
