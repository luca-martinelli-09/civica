//! Lo stato di un preventivo: si accetta, si rifiuta o si riapre finché non è fatturato.

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::estimates::{Estimate, one};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::estimates::invalid;
use crate::models::{self, PaymentPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EstimateStatus {
    /// `open`, `accepted` o `rejected`.
    pub status: String,
}

/// Accetta, rifiuta o riapre un preventivo non ancora fatturato. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates/{estimate}/status", tag = "money", params(("estimate" = Uuid, Path)),
    request_body = EstimateStatus, security(("session" = [])),
    responses((status = 200, body = Estimate), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(s): Valid<EstimateStatus>,
) -> laravel::Result<Json<Estimate>> {
    if !["open", "accepted", "rejected"].contains(&s.status.as_str()) {
        return Err(invalid("stato: aperto, accettato o rifiutato").into());
    }
    current.authorize(PaymentPolicy::record, ()).await?;
    let not_invoiced = models::Estimate::query()
        .filter(models::Estimate::id.eq(id))
        .filter(models::Estimate::status.ne("invoiced"));
    let done = update!(not_invoiced { status: &s.status }).await?;
    if done == 0 {
        one(id).await?;
        return Err(invalid("il preventivo è già diventato una fattura").into());
    }
    let saved = one(id).await?;
    Ok(Json(saved))
}
