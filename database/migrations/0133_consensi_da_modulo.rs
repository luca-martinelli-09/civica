//! Consensi raccolti su un modulo firmato: il giorno della firma (`given_on`), che può venire prima
//! dell'inserimento e della pubblicazione dell'informativa, e il canale `paper`.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_column("consent", "given_on").await? {
        return Ok(());
    }
    tx.schema()
        .alter("consent", |table| {
            table.date("given_on").nullable();
        })
        .await?;
    // SQL: agli atti già registrati il giorno italiano dell'inserimento (ente per ente, per la RLS),
    // poi obbligatorio col giorno di oggi come predefinito; il vincolo del canale con `paper`
    tx.query(
        r#"do $$ declare t uuid; begin
         for t in select id from platform.tenant loop
             perform set_config('app.tenant_id', t::text, true);
             update consent set given_on = ((recorded_at at time zone 'UTC') at time zone 'Europe/Rome')::date;
         end loop;
         perform set_config('app.tenant_id', '', true);
         end $$;
         alter table consent alter column given_on set not null,
             alter column given_on set default ((now() at time zone 'Europe/Rome')::date);
         alter table consent drop constraint if exists consent_channel_check;
         alter table consent add constraint consent_channel_check
             check (channel in ('online', 'desk', 'paper', 'paper_import'));"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
