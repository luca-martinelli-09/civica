//! Registro delle attività sportive dilettantistiche (RASD): quando tessere, attività e incarichi
//! sono stati comunicati, e i dati che il portale chiede per un'attività.
//! Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: `add column if not exists` e vincolo rilanciabile. `rasd_activity`:
    // { kind, level, disciplines, body, place }
    tx.query(
        r#"alter table card add column if not exists rasd_notified_on date;
         alter table offer add column if not exists rasd_notified_on date;
         alter table offer add column if not exists rasd_activity jsonb;
         alter table offer drop constraint if exists offer_rasd_activity_check;
         alter table offer add constraint offer_rasd_activity_check
             check (jsonb_typeof(rasd_activity) = 'object');"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
