//! Il cestino delle organizzazioni: quelle ancora ripristinabili e il ripristino, come per le persone.

use chrono::{DateTime, Utc};
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::Params;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::actions::trash::{RETENTION_DAYS, within_retention};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::Organization;
use crate::permissions::TRASH_RESTORE;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TrashedOrganization {
    pub id: Uuid,
    pub name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub deleted_at: DateTime<Utc>,
    pub deleted_by: Option<String>,
    /// Ultimo giorno utile per il ripristino.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub restorable_until: DateTime<Utc>,
}

/// Organizzazioni nel cestino ancora ripristinabili (non quelle unite in un'altra). Permesso
/// `trash.restore`.
#[utoipa::path(get, path = "/trash/organizations", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<TrashedOrganization>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TrashedOrganization>>> {
    current.require(TRASH_RESTORE).await?;
    // SQL: termine in giorni di calendario (`make_interval`) e nome di chi ha eliminato, da account
    // e persona
    let rows = crate::sql::query(
        "select o.id, o.name, o.deleted_at,
                (select d.first_name || ' ' || d.last_name from account a
                 join person d on d.tenant_id = a.tenant_id and d.id = a.person_id
                 where a.id = o.deleted_by_account_id) as deleted_by,
                o.deleted_at + make_interval(days => $1) as restorable_until
         from organization o
         where o.deleted_at > now() - make_interval(days => $1) and o.merged_into_organization_id is null
         order by o.deleted_at desc",
    )
    .bind(RETENTION_DAYS)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Ripristina un'organizzazione dal cestino, con tutti i collegamenti. Permesso `trash.restore`.
#[utoipa::path(post, path = "/organizations/{organization}/restore", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è nel cestino, è unita in un'altra o il termine è passato")))]
pub async fn restore(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(TRASH_RESTORE).await?;
    let restored = update!(Organization::query()
        .filter(Organization::id.eq(id))
        .filter(Organization::merged_into_organization_id.is_null())
        .filter(within_retention()) {
        deleted_at: None::<laravel::time::Timestamp>,
        deleted_by_account_id: None::<Uuid>,
    })
    .await?;
    if restored == 0 {
        return Err(AppError::NotFound.into());
    }
    events::emit("organization.restored", "organization", id, json!({})).await?;
    Ok(NoContent)
}
