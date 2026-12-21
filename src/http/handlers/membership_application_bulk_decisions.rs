//! L'approvazione in blocco delle domande di ammissione: una data e una delibera per tutte. Le
//! domande che non si possono approvare così si saltano, col motivo; le altre entrano nel libro.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_application_decisions::approve;
use crate::http::handlers::membership_applications::pending;
use crate::models::MembershipPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BulkApproval {
    pub application_ids: Vec<Uuid>,
    #[schema(value_type = NaiveDate)]
    pub decided_on: laravel::time::civil::Date,
    /// Delibera: obbligatoria se fra le domande ce n'è una con la modalità `board_resolution`.
    pub decision_ref: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SkippedApplication {
    pub id: Uuid,
    /// `not_found` (inesistente o già decisa), `membership.on_payment` (si accetta col pagamento
    /// della quota), `membership.signatures_missing`.
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BulkApprovalOutcome {
    /// I soci entrati nel libro.
    pub approved: usize,
    pub skipped: Vec<SkippedApplication>,
}

/// Approva in blocco domande in attesa con la stessa data e delibera. Permesso `membership.admit`.
#[utoipa::path(post, path = "/membership-applications/decisions", tag = "members",
    request_body = BulkApproval, security(("session" = [])),
    responses((status = 200, body = BulkApprovalOutcome),
              (status = 400, body = ErrorBody, description = "`membership.resolution_required`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(b): Valid<BulkApproval>,
) -> laravel::Result<Json<BulkApprovalOutcome>> {
    let reference = b
        .decision_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    current.authorize(MembershipPolicy::admit, ()).await?;
    let mut approved = 0;
    let mut skipped = vec![];
    let mut skip = |id, reason: &str| {
        skipped.push(SkippedApplication {
            id,
            reason: reason.into(),
        })
    };
    let mut seen = std::collections::HashSet::new();
    for id in b.application_ids.into_iter().filter(|id| seen.insert(*id)) {
        let (application, type_id, mode) = match pending(id).await {
            Ok(found) => found,
            Err(AppError::NotFound) => {
                skip(id, "not_found");
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        match mode.as_str() {
            "on_payment_with_ratification" => skip(id, "membership.on_payment"),
            // la delibera vale per tutte: senza, la richiesta intera è da correggere
            "board_resolution" if reference.is_none() => {
                return Err(AppError::ResolutionRequired.into());
            }
            _ => match approve(application, type_id, b.decided_on, reference).await {
                Ok(_) => approved += 1,
                Err(AppError::SignaturesMissing) => skip(id, "membership.signatures_missing"),
                Err(e) => return Err(e.into()),
            },
        }
    }
    Ok(Json(BulkApprovalOutcome { approved, skipped }))
}
