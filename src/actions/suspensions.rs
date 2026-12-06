//! Ripresa delle iscrizioni sospese: a mano o, alla data di fine, dal lavoro periodico.

use crate::sql::Fetch as _;
use laravel::db::{self, col};
use laravel::model::update;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{Enrollment, EnrollmentSuspension};
use crate::support::time::from_naive;

pub(crate) async fn resume_in(enrollment: Uuid) -> Result<bool, AppError> {
    // SQL: `update … returning` dello stato di prima, in una sola istruzione (una ripresa sola)
    let previous: Option<String> = crate::sql::query(
        "update enrollment_suspension set resumed_at = now(), ends_on = coalesce(ends_on, (now() at time zone 'Europe/Rome')::date)
         where enrollment_id = $1 and resumed_at is null returning previous_status",
    )
    .bind(enrollment)
    .scalar_optional()
    .await?;
    let Some(previous) = previous else {
        return Ok(false);
    };
    let suspended = Enrollment::query()
        .filter(Enrollment::id.eq(enrollment) & Enrollment::status.eq("suspended"));
    update!(suspended { status: previous }).await?;
    Ok(true)
}

/// Riprende le iscrizioni la cui sospensione è finita, ente per ente. Restituisce quante.
pub async fn resume_due() -> Result<usize, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let today = crate::tenancy::today_offline();
    let mut resumed = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let due = EnrollmentSuspension::query()
                .filter(EnrollmentSuspension::resumed_at.is_null())
                .filter(EnrollmentSuspension::ends_on.lt(from_naive(today)))
                .pluck(EnrollmentSuspension::enrollment_id)
                .await?;
            for enrollment in due {
                if resume_in(enrollment).await? {
                    resumed += 1;
                }
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "ripresa delle iscrizioni sospese", one);
    }
    Ok(resumed)
}
