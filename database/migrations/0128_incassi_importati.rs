//! L'import dei soci registra anche la quota pagata: le righe dell'import elencano l'incasso, che
//! l'annullo toglie.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("import_row", |table| {
            table.drop_check("import_row_entity_check");
            table.check(
                "import_row_entity_check",
                db::raw!("entity in ('person', 'membership', 'charge', 'payment', 'asset_loan', 'guardianship', 'enrollment', 'cash_entry')"),
            );
        })
        .await?;
    Ok(())
}
