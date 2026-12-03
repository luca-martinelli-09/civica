//! Gli inviti della capofila agli altri enti, per indirizzo. Permesso `network.manage`.

use laravel::db::{self, col};
use laravel::http::NoContent;
use laravel::prelude::Valid;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::networks::invalid;
use crate::permissions::NETWORK_MANAGE;
use crate::sql::Fetch as _;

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
    let network: Uuid = db::table("platform.network")
        .filter(col("owner_tenant_id").eq(current.tenant.id))
        .value("id")
        .await?
        .ok_or_else(|| invalid("prima si apre la rete"))?;
    let slug = &i.slug;
    let tenant: Uuid = db::table("platform.tenant")
        .filter(db::raw!("slug = lower(trim({slug}))") & col("status").eq("active"))
        .value("id")
        .await?
        .ok_or_else(|| invalid("ente sconosciuto"))?;
    if tenant == current.tenant.id {
        return Err(invalid("la capofila non si invita").into());
    }
    // SQL: upsert con la `where`: si reinvita solo un ente uscito
    crate::sql::query(
        "insert into platform.network_member (network_id, tenant_id) values ($1, $2)
         on conflict (network_id, tenant_id) do update set status = 'invited', changed_at = now()
         where platform.network_member.status = 'left'",
    )
    .bind(network)
    .bind(tenant)
    .exec()
    .await?;
    Ok(NoContent)
}
