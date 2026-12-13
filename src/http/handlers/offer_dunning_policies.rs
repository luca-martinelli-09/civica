//! La politica dei solleciti di un'offerta (null = eredita).

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::dunning_policies::{PolicyInput, set};
use crate::permissions::OFFER_MANAGE;

/// Politica dei solleciti dell'offerta (null = eredita). Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/dunning-policy", tag = "money", params(("offer" = Uuid, Path)),
    request_body = PolicyInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<PolicyInput>,
) -> laravel::Result<NoContent> {
    set(&current, "offer", OFFER_MANAGE, id, &p.policy).await
}
