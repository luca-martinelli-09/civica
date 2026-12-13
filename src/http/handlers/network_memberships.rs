//! Le reti a cui l'ente è invitato o aderisce: adesione con gli aggregati concessi, cambio e
//! uscita. Permesso `network.manage`.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::networks::invalid;
use crate::permissions::NETWORK_MANAGE;

pub use crate::actions::data::network_memberships::NetworkMembership;

/// Aggregati che un ente può concedere.
const SHARES: [&str; 3] = ["members", "enrollments", "revenue"];

/// Le reti a cui l'ente è invitato o aderisce, con gli aggregati che concede.
#[utoipa::path(get, path = "/network-memberships", tag = "network", security(("session" = [])),
    responses((status = 200, body = Vec<NetworkMembership>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<NetworkMembership>>> {
    current.require(NETWORK_MANAGE).await?;
    let rows = crate::actions::data::network_memberships::list(current.tenant.id).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NetworkConsent {
    /// Aggregati concessi: `members`, `enrollments`, `revenue`.
    pub shares: Vec<String>,
}

/// Aderisce alla rete (o cambia gli aggregati concessi). Senza aggregati l'ente resta nella rete
/// ma la capofila non vede nulla.
#[utoipa::path(put, path = "/network-memberships/{network_membership}", tag = "network", params(("network_membership" = Uuid, Path)),
    request_body = NetworkConsent, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<NetworkConsent>,
) -> laravel::Result<NoContent> {
    if c.shares.iter().any(|s| !SHARES.contains(&s.as_str())) {
        return Err(invalid("aggregato sconosciuto").into());
    }
    let mut shares = c.shares;
    shares.sort();
    shares.dedup();
    current.require(NETWORK_MANAGE).await?;
    let done =
        crate::actions::data::network_memberships::join(id, current.tenant.id, &shares).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Esce dalla rete (o rifiuta l'invito): la capofila non vede più nulla.
#[utoipa::path(delete, path = "/network-memberships/{network_membership}", tag = "network", params(("network_membership" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(NETWORK_MANAGE).await?;
    let done = crate::actions::data::network_memberships::leave(id, current.tenant.id).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
