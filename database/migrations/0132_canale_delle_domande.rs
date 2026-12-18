//! Da dove arriva una domanda di ammissione: dallo sportello, su carta o dall'area personale.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("membership_application", |table| {
            table.text("channel").default("desk");
            table.check(
                "membership_application_channel_check",
                db::raw!("channel in ('desk', 'paper', 'online')"),
            );
        })
        .await?;
    Ok(())
}
