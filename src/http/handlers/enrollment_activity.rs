//! Registro delle modifiche di un'iscrizione: l'iscrizione stessa, le sue scelte, sospensioni,
//! assegnazioni e addebiti, dalla più recente, campo per campo come nella scheda della persona.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::party_activity::{
    ActivityCategory, ActivityEntry, changes, custom_labels, name_references,
};
use crate::models::EnrollmentPolicy;

/// Registro delle modifiche di un'iscrizione, le ultime 200 voci. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}/activity", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<ActivityEntry>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    enrollment: crate::models::Enrollment,
) -> laravel::Result<Json<Vec<ActivityEntry>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let rows = crate::actions::data::enrollment_activity::list(enrollment.id).await?;
    let labels = custom_labels(&current.tenant.default_locale).await?;
    let mut items: Vec<ActivityEntry> = rows
        .into_iter()
        .map(|r| ActivityEntry {
            category: if r.entity == "charge" {
                ActivityCategory::Payments
            } else {
                ActivityCategory::Activities
            },
            changes: changes(r.before.map(|j| j.0), r.after.map(|j| j.0), &labels),
            id: r.id,
            at: r.at,
            author: r.author,
            by_operator: r.by_operator,
            action: r.action,
            entity: r.entity,
        })
        .collect();
    name_references(&mut items, &current.tenant.default_locale).await?;
    Ok(Json(items))
}
