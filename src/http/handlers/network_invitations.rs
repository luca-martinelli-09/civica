//! Gli inviti della capofila agli altri enti, per indirizzo. Permesso `network.manage`.

use crate::http::Valid;
use laravel::http::NoContent;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::networks::invalid;
use crate::permissions::NETWORK_MANAGE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NetworkInvite {
    /// Indirizzo dell'ente da invitare.
    pub slug: String,
}

/// Invita un ente nella rete; un ente uscito si può reinvitare.
#[utoipa::path(post, path = "/network/invitations", tag = "network", request_body = NetworkInvite,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`network.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(i): Valid<NetworkInvite>,
) -> laravel::Result<NoContent> {
    current.require(NETWORK_MANAGE).await?;
    let network: Uuid = crate::actions::data::network_invitations::network_of(current.tenant.id)
        .await?
        .ok_or_else(|| invalid("prima si apre la rete"))?;
    let tenant: Uuid = crate::actions::data::network_invitations::active_tenant(&i.slug)
        .await?
        .ok_or_else(|| invalid("ente sconosciuto"))?;
    if tenant == current.tenant.id {
        return Err(invalid("la capofila non si invita").into());
    }
    crate::actions::data::network_invitations::invite(network, tenant).await?;
    Ok(NoContent)
}
