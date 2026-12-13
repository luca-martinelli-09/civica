//! Le query di `http::handlers::email_bounces`.

use crate::sql::Fetch as _;

/// Registra il rimbalzo o la segnalazione nell'elenco di soppressione; se l'indirizzo è sospeso.
pub async fn suppress(email: &str, kind: &str, reason: Option<&str>) -> laravel::Result<bool> {
    // SQL: upsert che somma i rimbalzi temporanei e restituisce l'esito
    crate::sql::query(
        "insert into platform.email_suppression (email, kind, reason, soft_count, suppressed)
         values (lower(trim($1)), $2, $3, case when $2 = 'temporary' then 1 else 0 end, $2 <> 'temporary')
         on conflict (email) do update set
             kind = excluded.kind, reason = excluded.reason, updated_at = now(),
             soft_count = platform.email_suppression.soft_count + excluded.soft_count,
             suppressed = platform.email_suppression.suppressed or excluded.suppressed
                          or platform.email_suppression.soft_count + excluded.soft_count >= 3
         returning suppressed",
    )
    .bind(email)
    .bind(kind)
    .bind(reason)
    .scalar_one()
    .await
}
