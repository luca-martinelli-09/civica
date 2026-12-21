//! Le query di `http::handlers::offer_enrollment_bulk`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// L'istruzione dell'operazione in blocco (`approve`, o `withdraw` con un motivo); `None` se
/// l'operazione non è valida.
pub(crate) fn bulk_sql(action: &str, reason: &str) -> Option<&'static str> {
    match action {
        "approve" => Some(
            "update enrollment set status = 'active', activated_at = now()
             where offer_id = $1 and id = any($2) and status = 'pending_approval' returning id",
        ),
        "withdraw" if !reason.trim().is_empty() => Some(
            "update enrollment set status = 'withdrawn', withdrawn_at = now(), withdrawal_reason = $3,
                    ended_on = (now() at time zone 'Europe/Rome')::date
             where offer_id = $1 and id = any($2) and status not in ('withdrawn', 'rejected', 'transferred', 'completed')
             returning id",
        ),
        _ => None,
    }
}

/// Esegue l'operazione di `bulk_sql` sulle iscrizioni dell'offerta e dà gli id toccati.
pub async fn apply(
    sql: &str,
    offer: Uuid,
    enrollment_ids: &[Uuid],
    reason: &str,
) -> laravel::Result<Vec<Uuid>> {
    // SQL: `update … returning` degli id toccati, in una sola istruzione
    crate::sql::query_built(sql)
        .bind(offer)
        .bind(enrollment_ids)
        .bind(reason)
        .scalar_all()
        .await
}
