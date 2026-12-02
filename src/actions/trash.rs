//! Cestino (analisi §16, M18): una persona eliminata sparisce da elenchi e ricerche ma resta con
//! tutti i suoi collegamenti, ripristinabile per `RETENTION_DAYS` giorni; poi il worker la
//! anonimizza.

use laravel::db::{self, col};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::Person;

// shortcut: 30 giorni fissi; diventa un'impostazione dell'ente (7–90) con platform.tenant.settings.
pub(crate) const RETENTION_DAYS: i32 = 30;

/// Nel cestino da meno di `RETENTION_DAYS` giorni (di calendario, nel fuso dell'ente).
pub(crate) fn within_retention() -> db::Condition {
    let days = RETENTION_DAYS;
    db::raw!("deleted_at > now() - make_interval(days => {days}::int)").into()
}

/// Le persone nel cestino da più di `RETENTION_DAYS` giorni non si ripristinano più: si
/// anonimizzano come per il diritto alla cancellazione, perché i loro dati non restino (worker).
pub async fn purge() -> Result<u64, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut purged = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let days = RETENTION_DAYS;
            let due = Person::query()
                .filter(db::raw!(
                    "deleted_at < now() - make_interval(days => {days}::int)"
                ))
                .filter(Person::merged_into_person_id.is_null())
                .filter(
                    !(Person::first_name.eq("Persona")
                        & Person::last_name.like_case_sensitive("anonima %")),
                )
                .lock_for_update()
                .skip_locked()
                .pluck(Person::id)
                .await?;
            for id in due {
                crate::actions::gdpr::anonymize(id, None).await?;
                purged += 1;
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "cestino svuotato", one);
    }
    Ok(purged)
}
