//! Come le attività si presentano nel portale e sulle pagine pubbliche: l'ordine scelto dall'ente
//! (`offer.sort`; vuoto = dopo quelle ordinate, per nome) e il prezzo della scheda, sostituito da un
//! testo (`price_label`) o nascosto (`price_hidden`). Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_column("offer", "sort").await? {
        return Ok(());
    }
    tx.schema()
        .alter("offer", |table| {
            table.integer("sort").nullable();
            table.text("price_label").nullable();
            table.boolean("price_hidden").default(false);
        })
        .await?;
    Ok(())
}
