//! Le operazioni in blocco sugli iscritti di più offerte (la pagina Iscritti): approvare,
//! ritirare (offerta per offerta, col ripescaggio dalla lista d'attesa) o dare lo stesso
//! insegnante, senza orario. Le iscrizioni che non si possono trattare si saltano.

use std::collections::BTreeMap;

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::batch::{self, BatchOutcome, SkippedItem};
use crate::actions::data::enrollment_assignments::AssignmentInput;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::{enrollment_assignments, offer_enrollment_bulk};
use crate::models::{Enrollment, EnrollmentPolicy};
use crate::permissions::ASSIGNMENT_WRITE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EnrollmentBatch {
    pub enrollment_ids: Vec<Uuid>,
    /// `approve`, `withdraw` (con `reason`) o `assign` (con `staff_person_id` e `valid_from`).
    pub action: String,
    #[serde(default)]
    pub reason: String,
    pub staff_person_id: Option<Uuid>,
    /// Da quando vale l'insegnante; assente = oggi.
    #[serde(default)]
    #[schema(value_type = Option<chrono::NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
}

/// Approva, ritira o assegna a un insegnante iscrizioni di offerte diverse. Le iscrizioni non nello
/// stato giusto si saltano con `enrollment.status`. Permesso `enrollment.write` (approvare,
/// ritirare) o `assignment.write` (assegnare).
#[utoipa::path(post, path = "/enrollments/batch", tag = "offers", request_body = EnrollmentBatch,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.bulk_invalid`, `bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(b): Valid<EnrollmentBatch>,
) -> laravel::Result<Json<BatchOutcome>> {
    if b.action == "assign" {
        current.require(ASSIGNMENT_WRITE).await?;
        let staff = b.staff_person_id.ok_or(AppError::BulkInvalid)?;
        let input = AssignmentInput {
            staff_person_id: staff,
            space_id: None,
            dtstart: None,
            duration_minutes: None,
            rrule: None,
            valid_from: b.valid_from,
        };
        let (current, input) = (&current, &input);
        let out = batch::each(&b.enrollment_ids, |id| async move {
            enrollment_assignments::assign(current, id, input).await?;
            Ok(())
        })
        .await?;
        return Ok(Json(out));
    }
    current.authorize(EnrollmentPolicy::write, ()).await?;
    if crate::actions::data::offer_enrollment_bulk::bulk_sql(&b.action, &b.reason).is_none() {
        return Err(AppError::BulkInvalid.into());
    }
    if b.enrollment_ids.len() > batch::MAX_ITEMS {
        return Err(AppError::BulkChangeInvalid("bulk.too_many").into());
    }
    // offerta per offerta, come dalla sua pagina
    let found = Enrollment::query()
        .filter(Enrollment::id.is_in(&b.enrollment_ids))
        .get()
        .await?;
    let mut by_offer: BTreeMap<Uuid, Vec<Uuid>> = BTreeMap::new();
    for e in &found {
        by_offer.entry(e.offer_id).or_default().push(e.id);
    }
    let mut skipped: Vec<Uuid> = vec![];
    for (offer, ids) in by_offer {
        let out = offer_enrollment_bulk::run(&current, offer, &ids, &b.action, &b.reason).await?;
        skipped.extend(out.skipped);
    }
    let mut out = BatchOutcome::default();
    for id in b.enrollment_ids {
        if out.done.contains(&id) || out.skipped.iter().any(|s| s.id == id) {
            continue;
        }
        let reason = match () {
            _ if !found.iter().any(|e| e.id == id) => "not_found",
            _ if skipped.contains(&id) => "enrollment.status",
            _ => {
                out.done.push(id);
                continue;
            }
        };
        out.skipped.push(SkippedItem {
            id,
            reason: reason.into(),
        });
    }
    if out.done.is_empty() && out.skipped.is_empty() {
        return Err(AppError::BulkChangeInvalid("bulk.target_empty").into());
    }
    Ok(Json(out))
}
