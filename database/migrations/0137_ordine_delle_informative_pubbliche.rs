//! L'ordine delle informative pubbliche nella pagina trasparenza, scelto dall'ente
//! (`notice_page.position`; a pari posizione per titolo). Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_column("notice_page", "position").await? {
        return Ok(());
    }
    tx.schema()
        .alter("notice_page", |table| {
            table.integer("position").default(0);
        })
        .await?;
    Ok(())
}
