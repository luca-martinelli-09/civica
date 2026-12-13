//! Politiche dei solleciti dell'entità giuridica e dell'offerta (null = eredita).

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::dunning::check;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;
use crate::permissions::{OFFER_MANAGE, STRUCTURE_MANAGE};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PolicyInput {
    /// `{ reminders: [{days_before}], notices: [{days_after}], escalate_after_days }`; null = eredita.
    #[schema(value_type = Object)]
    pub policy: Value,
}

/// Politica dei solleciti dell'entità giuridica. Permesso `person.read`.
#[utoipa::path(get, path = "/legal-entities/{legal_entity}/dunning-policy", tag = "money", params(("legal_entity" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Object)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Value>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let policy = crate::actions::data::dunning_policies::legal_entity_policy(id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(policy.unwrap_or(Value::Null)))
}

async fn set(
    current: &CurrentAccount,
    table: &'static str,
    permission: &'static str,
    id: Uuid,
    policy: &Value,
) -> laravel::Result<NoContent> {
    check(policy).map_err(AppError::PriceInvalid)?;
    current.require(permission).await?;
    let done = crate::actions::data::dunning_policies::set(table, id, policy).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Imposta la politica dei solleciti dell'entità giuridica. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/dunning-policy", tag = "money", params(("legal_entity" = Uuid, Path)),
    request_body = PolicyInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<PolicyInput>,
) -> laravel::Result<NoContent> {
    set(&current, "legal_entity", STRUCTURE_MANAGE, id, &p.policy).await
}

/// Politica dei solleciti dell'offerta (null = eredita). Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/dunning-policy", tag = "money", params(("offer" = Uuid, Path)),
    request_body = PolicyInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid`")))]
pub async fn update_offer(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<PolicyInput>,
) -> laravel::Result<NoContent> {
    set(&current, "offer", OFFER_MANAGE, id, &p.policy).await
}
