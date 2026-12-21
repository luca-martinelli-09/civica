//! Le iscrizioni concluse: finita l'offerta (o la sua stagione) passano da sole a `completed`.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: il vincolo di controllo si sostituisce, lo schema builder non lo modifica
    tx.query(
        r#"alter table enrollment drop constraint enrollment_status_check;
         alter table enrollment add constraint enrollment_status_check
             check (status in ('pending_payment', 'pending_approval', 'pending_signature', 'waitlisted',
                               'place_offered', 'active', 'trial', 'suspended', 'withdrawn',
                               'transferred', 'rejected', 'completed'));"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
