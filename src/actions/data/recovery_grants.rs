//! Le query di `http::handlers::recovery_grants`.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Concede il recupero della lezione all'iscrizione, o riapre un diritto annullato: le righe scritte.
pub async fn grant(
    enrollment: Uuid,
    occurrence: Uuid,
    granted_by_person_id: Uuid,
    expires_on: Option<NaiveDate>,
) -> laravel::Result<u64> {
    // SQL: upsert con una `where`: si riapre solo un diritto annullato, e l'esito lo dice
    crate::sql::query(
        "insert into recovery_credit (enrollment_id, source_occurrence_id, reason, granted_by_person_id, expires_on)
         values ($1, $2, 'granted', $3, $4)
         on conflict (tenant_id, source_occurrence_id, enrollment_id)
             do update set status = 'open', reason = 'granted', granted_by_person_id = $3, expires_on = $4
             where recovery_credit.status = 'void'",
    )
    .bind(enrollment)
    .bind(occurrence)
    .bind(granted_by_person_id)
    .bind(expires_on)
    .exec()
    .await
}
