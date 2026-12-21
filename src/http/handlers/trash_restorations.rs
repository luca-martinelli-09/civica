//! Il ripristino in blocco dal cestino: persone e organizzazioni insieme, ognuna con i suoi
//! collegamenti. Chi non è più ripristinabile si salta.

use crate::http::Valid;
use laravel::http::Json;
use uuid::Uuid;

use crate::actions::batch::{self, BatchOutcome};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::{organization_restorations, person_restorations};
use crate::permissions::TRASH_RESTORE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TrashRestoration {
    #[serde(default)]
    pub person_ids: Vec<Uuid>,
    #[serde(default)]
    pub organization_ids: Vec<Uuid>,
}

/// Ripristina in blocco persone e organizzazioni dal cestino; chi non c'è più o ha passato il
/// termine si salta con `not_found`. Permesso `trash.restore`.
#[utoipa::path(post, path = "/trash/restorations", tag = "persons", request_body = TrashRestoration,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<TrashRestoration>,
) -> laravel::Result<Json<BatchOutcome>> {
    current.require(TRASH_RESTORE).await?;
    if r.person_ids.len() + r.organization_ids.len() > batch::MAX_ITEMS {
        return Err(AppError::BulkChangeInvalid("bulk.too_many").into());
    }
    let mut out = BatchOutcome::default();
    if !r.person_ids.is_empty() {
        out = batch::each(&r.person_ids, person_restorations::restore).await?;
    }
    if !r.organization_ids.is_empty() {
        let orgs = batch::each(&r.organization_ids, organization_restorations::restore).await?;
        out.done.extend(orgs.done);
        out.skipped.extend(orgs.skipped);
    }
    if out.done.is_empty() && out.skipped.is_empty() {
        return Err(AppError::BulkChangeInvalid("bulk.target_empty").into());
    }
    Ok(Json(out))
}
