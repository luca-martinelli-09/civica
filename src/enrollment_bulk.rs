//! Operazioni in blocco sulle iscrizioni di un'offerta, per le giornate di iscrizione allo
//! sportello: approvare chi è in attesa di approvazione, ritirare più iscritti insieme (con un solo
//! ripescaggio dalla lista d'attesa alla fine). Le iscrizioni non nello stato giusto si saltano.

use crate::State;
use axum::Json;
use axum::extract::Path;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::ENROLLMENT_WRITE;

#[derive(Deserialize, utoipa::ToSchema)]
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
#[utoipa::path(post, path = "/offers/{id}/enrollments/bulk", tag = "offers", params(("id" = Uuid, Path)),
    request_body = BulkInput, security(("session" = [])),
    responses((status = 200, body = BulkOutcome), (status = 400, body = ErrorBody, description = "`enrollment.bulk_invalid`")))]
pub async fn bulk(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(b): Json<BulkInput>,
) -> Result<Json<BulkOutcome>, AppError> {
    let sql = match b.action.as_str() {
        "approve" => {
            "update enrollment set status = 'active', activated_at = now()
             where offer_id = $1 and id = any($2) and status = 'pending_approval' returning id"
        }
        "withdraw" if !b.reason.trim().is_empty() => {
            "update enrollment set status = 'withdrawn', withdrawn_at = now(), withdrawal_reason = $3,
                    ended_on = current_date
             where offer_id = $1 and id = any($2) and status not in ('withdrawn', 'rejected', 'transferred')
             returning id"
        }
        _ => return Err(AppError::BulkInvalid),
    };
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let done: Vec<Uuid> = sqlx::query_scalar(sql)
        .bind(offer)
        .bind(&b.enrollment_ids)
        .bind(b.reason.trim())
        .fetch_all(&mut *tx)
        .await?;
    if b.action == "withdraw" {
        let today = crate::tenancy::today(&mut tx).await?;
        for id in &done {
            crate::credit::withdraw_charges(&mut tx, *id, today, b.reason.trim()).await?;
        }
    }
    let promoted = if b.action == "withdraw" && !done.is_empty() {
        crate::enrollments::promote(&mut tx, &current, offer).await?
    } else {
        vec![]
    };
    tx.commit().await?;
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
