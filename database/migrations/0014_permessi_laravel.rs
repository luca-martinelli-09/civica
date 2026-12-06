//! I permessi di `app_user` sulle tabelle di Laravel (code e cache).
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Le tabelle di Laravel (code e cache) non hanno `tenant_id` né RLS: un job porta il suo ente nel payload.
    tx.query(
        r#"grant select, insert, update, delete on jobs, failed_jobs, job_batches, job_batch_jobs, cache, cache_locks to app_user;"#,
    )
    .statement()
    .await?;

    // Le sequenze, per gli identificativi generati.
    tx.query(
        r#"grant usage, select on all sequences in schema public to app_user;"#,
    )
    .statement()
    .await?;
    Ok(())
}
