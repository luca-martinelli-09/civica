//! Operazioni in blocco sulle iscrizioni di un'offerta, per le giornate di iscrizione allo
//! sportello: approvare chi è in attesa di approvazione, ritirare più iscritti insieme (con un solo
//! ripescaggio dalla lista d'attesa alla fine). Le iscrizioni non nello stato giusto si saltano.

use crate::http::Valid;
use crate::sql::Fetch as _;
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
    let sql = match b.action.as_str() {
        "approve" => {
            "update enrollment set status = 'active', activated_at = now()
             where offer_id = $1 and id = any($2) and status = 'pending_approval' returning id"
        }
        "withdraw" if !b.reason.trim().is_empty() => {
            "update enrollment set status = 'withdrawn', withdrawn_at = now(), withdrawal_reason = $3,
                    ended_on = (now() at time zone 'Europe/Rome')::date
             where offer_id = $1 and id = any($2) and status not in ('withdrawn', 'rejected', 'transferred')
             returning id"
        }
        _ => return Err(AppError::BulkInvalid.into()),
    };
    current.authorize(EnrollmentPolicy::write, ()).await?;
    // SQL: `update … returning` degli id toccati, in una sola istruzione
    let done: Vec<Uuid> = crate::sql::query_built(sql)
        .bind(offer)
        .bind(&b.enrollment_ids)
        .bind(b.reason.trim())
        .scalar_all()
        .await?;
    if b.action == "withdraw" {
        let today = crate::tenancy::today().await?;
        for id in &done {
            crate::actions::credit::withdraw_charges(*id, today, b.reason.trim()).await?;
        }
    }
    let promoted = if b.action == "withdraw" && !done.is_empty() {
        crate::actions::enrollments::promote(&current, offer).await?
    } else {
        vec![]
    };
    Ok(Json(BulkOutcome {
        done: done.len(),
        skipped: b
            .enrollment_ids
            .into_iter()
            .filter(|id| !done.contains(id))
            .collect(),
        promoted,
    }))
}
