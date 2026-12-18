//! Il modulo della domanda di ammissione scelto dall'ente, e i campi del socio compilati con la
//! domanda, che passano al socio quando è approvata.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("membership_application", |table| {
            table.jsonb("custom").default("{}");
        })
        .await?;
    // SQL: colonna della piattaforma con il suo permesso
    tx.query(
        r#"alter table platform.tenant add column if not exists membership_application_flow jsonb;
         grant update (membership_application_flow) on platform.tenant to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
