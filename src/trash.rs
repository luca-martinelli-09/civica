//! Cestino (analisi §16, M18): una persona eliminata sparisce da elenchi e ricerche ma resta con
//! tutti i suoi collegamenti, ripristinabile per `RETENTION_DAYS` giorni.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::permissions::{PERSON_WRITE, TRASH_RESTORE};

// shortcut: 30 giorni fissi; diventa un'impostazione dell'ente (7–90) con platform.tenant.settings.
const RETENTION_DAYS: i32 = 30;

/// Sposta una persona nel cestino. Chi ha un account attivo si disattiva prima. Permesso `person.write`.
#[utoipa::path(delete, path = "/persons/{id}", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Nel cestino"),
              (status = 400, body = ErrorBody, description = "`person.has_account`: ha un account attivo"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn delete(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let has_account: Option<bool> = sqlx::query_scalar(
        "select exists (select 1 from account a where a.tenant_id = p.tenant_id and a.person_id = p.id
                         and a.status = 'active')
         from person p where p.id = $1 and p.deleted_at is null",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    match has_account {
        None => return Err(AppError::NotFound),
        Some(true) => return Err(AppError::PersonHasAccount),
        Some(false) => {}
    }
    sqlx::query("update person set deleted_at = now(), deleted_by_account_id = $2 where id = $1")
        .bind(id)
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    events::emit(&mut tx, "person.deleted", "person", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TrashedPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub deleted_at: DateTime<Utc>,
    pub deleted_by: Option<String>,
    /// Ultimo giorno utile per il ripristino.
    pub restorable_until: DateTime<Utc>,
}

/// Persone nel cestino ancora ripristinabili. Permesso `trash.restore`.
#[utoipa::path(get, path = "/trash", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<TrashedPerson>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<TrashedPerson>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, TRASH_RESTORE).await?;
    let rows = sqlx::query_as(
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
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Ripristina una persona dal cestino, con tutti i collegamenti. Permesso `trash.restore`.
#[utoipa::path(post, path = "/persons/{id}/restore", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Ripristinata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è nel cestino o il termine è passato")))]
pub async fn restore(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, TRASH_RESTORE).await?;
    let restored = sqlx::query(
        "update person set deleted_at = null, deleted_by_account_id = null
         where id = $1 and deleted_at > now() - make_interval(days => $2)",
    )
    .bind(id)
    .bind(RETENTION_DAYS)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if restored == 0 {
        return Err(AppError::NotFound);
    }
    events::emit(&mut tx, "person.restored", "person", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Le persone nel cestino da più di `RETENTION_DAYS` giorni non si ripristinano più: si
/// anonimizzano come per il diritto alla cancellazione, perché i loro dati non restino (worker).
pub async fn purge(pool: &sqlx::PgPool) -> Result<u64, AppError> {
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let mut purged = 0;
    for tenant in tenants {
        let one = async {
            let mut tx = crate::tenancy::begin(pool, tenant).await?;
            let due: Vec<Uuid> = sqlx::query_scalar(
                "select id from person
                 where deleted_at < now() - make_interval(days => $1) and merged_into_person_id is null
                   and not (first_name = 'Persona' and last_name like 'anonima %')
                 for update skip locked",
            )
            .bind(RETENTION_DAYS)
            .fetch_all(&mut *tx)
            .await?;
            for id in due {
                crate::gdpr::anonymize(&mut tx, id, None).await?;
                purged += 1;
            }
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "cestino svuotato", one);
    }
    Ok(purged)
}
