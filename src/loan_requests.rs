//! Richieste di un bene dal portale: la famiglia chiede, per sé o per un figlio, un bene di una
//! categoria (lo strumento, la divisa) con una nota; la segreteria la vede fra le richieste aperte
//! e la segna come evasa (dopo aver fatto la consegna) o rifiutata, con una nota che la famiglia
//! legge nel portale.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{LOAN_MANAGE, PERSON_READ};
use crate::structure::Saved;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::AssetInvalid(why.into())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct LoanRequest {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub category: String,
    pub category_name: String,
    pub note: Option<String>,
    /// `open`, `fulfilled`, `rejected`.
    pub status: String,
    pub decision_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

const REQUESTS: &str =
    "select r.id, r.person_id, p.first_name || ' ' || p.last_name as person_name,
        c.code as category, coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it') as category_name,
        r.note, r.status, r.decision_note, r.created_at
     from loan_request r
     join person p on p.tenant_id = r.tenant_id and p.id = r.person_id
     join asset_category c on c.tenant_id = r.tenant_id and c.id = r.asset_category_id";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RequestableCategory {
    pub code: String,
    pub name: String,
}

/// Le categorie di beni che si possono chiedere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-categories", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<RequestableCategory>)))]
pub async fn categories(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<RequestableCategory>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let rows = sqlx::query_as(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name from asset_category
         where active order by 2",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanRequestInput {
    /// Chi accede o un figlio di cui è tutore.
    pub person_id: Uuid,
    pub category: String,
    pub note: Option<String>,
}

/// Chiede un bene dal portale, per sé o per un figlio. Una sola richiesta aperta per persona e
/// categoria. Basta l'accesso.
#[utoipa::path(post, path = "/portal/loan-requests", tag = "portal", request_body = LoanRequestInput,
    security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn ask(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(r): Json<LoanRequestInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > 1000) {
        return Err(invalid("nota troppo lunga"));
    }
    let mut tx = current.begin(&state.pool).await?;
    crate::portal::visible(&mut tx, current.person_id, r.person_id).await?;
    let category: Uuid =
        sqlx::query_scalar("select id from asset_category where code = $1 and active")
            .bind(&r.category)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    let open: bool = sqlx::query_scalar(
        "select exists (select 1 from loan_request where person_id = $1 and asset_category_id = $2 and status = 'open')",
    )
    .bind(r.person_id)
    .bind(category)
    .fetch_one(&mut *tx)
    .await?;
    if open {
        return Err(invalid("c'è già una richiesta aperta"));
    }
    let id: Uuid = sqlx::query_scalar(
        "insert into loan_request (person_id, asset_category_id, note, requested_by_account_id)
         values ($1, $2, $3, $4) returning id",
    )
    .bind(r.person_id)
    .bind(category)
    .bind(note)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Le richieste della famiglia, con l'esito. Basta l'accesso.
#[utoipa::path(get, path = "/portal/loan-requests", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<LoanRequest>)))]
pub async fn mine(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<LoanRequest>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let family: Vec<Uuid> = crate::portal::family(&mut tx, current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let rows = sqlx::query_as(&format!(
        "{REQUESTS} where r.person_id = any($2) order by r.created_at desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(&family)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Le richieste aperte, dalle più vecchie. Permesso `person.read`.
#[utoipa::path(get, path = "/loan-requests", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<LoanRequest>)))]
pub async fn open(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<LoanRequest>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{REQUESTS} where r.status = 'open' order by r.created_at"
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanRequestDecision {
    /// `fulfilled` o `rejected`.
    pub status: String,
    pub note: Option<String>,
}

/// Segna la richiesta come evasa o rifiutata, con una nota per la famiglia. Permesso `loan.manage`.
#[utoipa::path(post, path = "/loan-requests/{id}/decision", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = LoanRequestDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn decide(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(d): Json<LoanRequestDecision>,
) -> Result<StatusCode, AppError> {
    if !["fulfilled", "rejected"].contains(&d.status.as_str()) {
        return Err(invalid("esito: evasa o rifiutata"));
    }
    let note = d.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > 1000) {
        return Err(invalid("nota troppo lunga"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LOAN_MANAGE).await?;
    let done = sqlx::query(
        "update loan_request set status = $2, decision_note = $3, decided_at = now()
         where id = $1 and status = 'open'",
    )
    .bind(id)
    .bind(&d.status)
    .bind(note)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
