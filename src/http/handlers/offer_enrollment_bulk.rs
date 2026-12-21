//! Operazioni in blocco sulle iscrizioni di un'offerta, per le giornate di iscrizione allo
//! sportello: approvare chi è in attesa di approvazione, ritirare più iscritti insieme (con un solo
//! ripescaggio dalla lista d'attesa alla fine). Le iscrizioni non nello stato giusto si saltano.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::EnrollmentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BulkInput {
    pub enrollment_ids: Vec<Uuid>,
    /// `approve` o `withdraw`.
    pub action: String,
    /// Motivo del ritiro.
    #[serde(default)]
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BulkOutcome {
    pub done: usize,
    /// Iscrizioni non nello stato giusto (già ritirate, non in attesa di approvazione…): saltate.
    pub skipped: Vec<Uuid>,
    /// Iscrizioni passate dalla lista d'attesa ai posti liberati.
    pub promoted: Vec<Uuid>,
}

/// Approva o ritira in blocco iscrizioni dell'offerta. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/offers/{offer}/enrollments/bulk", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = BulkInput, security(("session" = [])),
    responses((status = 200, body = BulkOutcome), (status = 400, body = ErrorBody, description = "`enrollment.bulk_invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(b): Valid<BulkInput>,
) -> laravel::Result<Json<BulkOutcome>> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    Ok(Json(
        run(&current, offer, &b.enrollment_ids, &b.action, &b.reason).await?,
    ))
}

/// Approva o ritira le iscrizioni date dell'offerta; lo usano anche le operazioni sugli iscritti di
/// più offerte.
pub(crate) async fn run(
    current: &CurrentAccount,
    offer: Uuid,
    ids: &[Uuid],
    action: &str,
    reason: &str,
) -> Result<BulkOutcome, AppError> {
    let Some(sql) = crate::actions::data::offer_enrollment_bulk::bulk_sql(action, reason) else {
        return Err(AppError::BulkInvalid);
    };
    let done =
        crate::actions::data::offer_enrollment_bulk::apply(sql, offer, ids, reason.trim()).await?;
    if action == "withdraw" {
        let today = crate::tenancy::today().await?;
        for id in &done {
            crate::actions::credit::withdraw_charges(*id, today, reason.trim()).await?;
        }
    }
    let promoted = if action == "withdraw" && !done.is_empty() {
        crate::actions::enrollments::promote(current, offer).await?
    } else {
        vec![]
    };
    Ok(BulkOutcome {
        done: done.len(),
        skipped: ids
            .iter()
            .copied()
            .filter(|id| !done.contains(id))
            .collect(),
        promoted,
    })
}
