//! Il cestino delle persone: quelle ancora ripristinabili e il ripristino.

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
use crate::models::Person;
use crate::permissions::TRASH_RESTORE;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TrashedPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub deleted_at: DateTime<Utc>,
    pub deleted_by: Option<String>,
    /// Ultimo giorno utile per il ripristino.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub restorable_until: DateTime<Utc>,
}

/// Persone nel cestino ancora ripristinabili. Permesso `trash.restore`.
#[utoipa::path(get, path = "/trash", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<TrashedPerson>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TrashedPerson>>> {
    current.require(TRASH_RESTORE).await?;
    // SQL: termine in giorni di calendario nel fuso dell'ente (`make_interval`) e nome di chi ha
    // eliminato, da account e persona
    let rows = crate::sql::query(
        "select p.id, p.first_name, p.last_name, p.deleted_at,
                (select d.first_name || ' ' || d.last_name from account a
                 join person d on d.tenant_id = a.tenant_id and d.id = a.person_id
                 where a.id = p.deleted_by_account_id) as deleted_by,
                p.deleted_at + make_interval(days => $1) as restorable_until
         from person p
         where p.deleted_at > now() - make_interval(days => $1)
         order by p.deleted_at desc",
    )
    .bind(RETENTION_DAYS)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Ripristina una persona dal cestino, con tutti i collegamenti. Permesso `trash.restore`.
#[utoipa::path(post, path = "/persons/{person}/restore", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è nel cestino o il termine è passato")))]
pub async fn restore(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(TRASH_RESTORE).await?;
    let restored = update!(Person::query()
        .filter(Person::id.eq(id))
        .filter(within_retention()) {
        deleted_at: None::<laravel::time::Timestamp>,
        deleted_by_account_id: None::<Uuid>,
    })
    .await?;
    if restored == 0 {
        return Err(AppError::NotFound.into());
    }
    events::emit("person.restored", "person", id, json!({})).await?;
    Ok(NoContent)
}
