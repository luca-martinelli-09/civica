//! Cestino (analisi §16, M18): una persona eliminata sparisce da elenchi e ricerche ma resta con
//! tutti i suoi collegamenti, ripristinabile per `RETENTION_DAYS` giorni.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use laravel::db::{self, col};
use laravel::model::update;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{Account, Person};
use crate::permissions::{PERSON_WRITE, TRASH_RESTORE};

// shortcut: 30 giorni fissi; diventa un'impostazione dell'ente (7–90) con platform.tenant.settings.
const RETENTION_DAYS: i32 = 30;

/// Sposta una persona nel cestino. Chi ha un account attivo si disattiva prima. Permesso `person.write`.
#[utoipa::path(delete, path = "/persons/{person}", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Nel cestino"),
              (status = 400, body = ErrorBody, description = "`person.has_account`: ha un account attivo"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn delete(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.require(PERSON_WRITE).await?;
    let mut person = Person::query()
        .filter(Person::id.eq(id) & Person::deleted_at.is_null())
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let has_account = Account::query()
        .filter(Account::person_id.eq(id) & Account::status.eq("active"))
        .exists()
        .await?;
    if has_account {
        return Err(AppError::PersonHasAccount);
    }
    update!(person {
        deleted_at: laravel::now().timestamp(),
        deleted_by_account_id: current.id,
    })
    .await?;
    events::emit("person.deleted", "person", id, json!({})).await?;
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
pub async fn list(current: CurrentAccount) -> Result<Json<Vec<TrashedPerson>>, AppError> {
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
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    current.require(TRASH_RESTORE).await?;
    let restored = update!(Person::query()
        .filter(Person::id.eq(id))
        .filter(within_retention()) {
        deleted_at: None::<laravel::time::Timestamp>,
        deleted_by_account_id: None::<Uuid>,
    })
    .await?;
    if restored == 0 {
        return Err(AppError::NotFound);
    }
    events::emit("person.restored", "person", id, json!({})).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Le persone nel cestino da più di `RETENTION_DAYS` giorni non si ripristinano più: si
/// anonimizzano come per il diritto alla cancellazione, perché i loro dati non restino (worker).
/// Nel cestino da meno di `RETENTION_DAYS` giorni (di calendario, nel fuso dell'ente).
fn within_retention() -> db::Condition {
    let days = RETENTION_DAYS;
    db::raw!("deleted_at > now() - make_interval(days => {days}::int)").into()
}

pub async fn purge() -> Result<u64, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut purged = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let days = RETENTION_DAYS;
            let due = Person::query()
                .filter(db::raw!(
                    "deleted_at < now() - make_interval(days => {days}::int)"
                ))
                .filter(Person::merged_into_person_id.is_null())
                .filter(
                    !(Person::first_name.eq("Persona")
                        & Person::last_name.like_case_sensitive("anonima %")),
                )
                .lock_for_update()
                .skip_locked()
                .pluck(Person::id)
                .await?;
            for id in due {
                crate::actions::gdpr::anonymize(id, None).await?;
                purged += 1;
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "cestino svuotato", one);
    }
    Ok(purged)
}
