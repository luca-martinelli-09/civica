//! Richieste di un bene dal portale: la famiglia chiede, per sé o per un figlio, un bene di una
//! categoria (lo strumento, la divisa) con una nota; la segreteria la vede fra le richieste aperte
//! e la segna come evasa (dopo aver fatto la consegna) o rifiutata, con una nota che la famiglia
//! legge nel portale.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::{create, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, AssetCategory, InventoryPolicy};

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

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RequestableCategory {
    pub code: String,
    pub name: String,
}

/// Le categorie di beni che si possono chiedere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-categories", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<RequestableCategory>)))]
pub async fn categories(
    current: CurrentAccount,
) -> Result<Json<Vec<RequestableCategory>>, AppError> {
    let locale = &current.tenant.default_locale;
    let rows = db::table("asset_category")
        .select(["code"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .filter(col("active").eq(true))
        .order_by("name")
        .get()
        .await?;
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
    current: CurrentAccount,
    Json(r): Json<LoanRequestInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > 1000) {
        return Err(invalid("nota troppo lunga"));
    }
    crate::portal::visible(current.person_id, r.person_id).await?;
    let category = AssetCategory::query()
        .filter(AssetCategory::code.eq(&r.category) & AssetCategory::active.eq(true))
        .value(AssetCategory::id)
        .await?
        .ok_or(AppError::NotFound)?;
    let open = models::LoanRequest::query()
        .filter(
            models::LoanRequest::person_id.eq(r.person_id)
                & models::LoanRequest::asset_category_id.eq(category)
                & models::LoanRequest::status.eq("open"),
        )
        .exists()
        .await?;
    if open {
        return Err(invalid("c'è già una richiesta aperta"));
    }
    let request = create!(models::LoanRequest {
        person_id: r.person_id,
        asset_category_id: category,
        note: note.map(str::to_owned),
        requested_by_account_id: current.id,
    })
    .await?;
    Ok((StatusCode::CREATED, Json(Saved { id: request.id })))
}

/// Le richieste della famiglia, con l'esito. Basta l'accesso.
#[utoipa::path(get, path = "/portal/loan-requests", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<LoanRequest>)))]
pub async fn mine(current: CurrentAccount) -> Result<Json<Vec<LoanRequest>>, AppError> {
    let family: Vec<Uuid> = crate::portal::family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    // SQL: persona e categoria dalle loro tabelle, date del contratto
    let rows = crate::sql::query_built(&format!(
        "{REQUESTS} where r.person_id = any($2) order by r.created_at desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(&family)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Le richieste aperte, dalle più vecchie. Permesso `person.read`.
#[utoipa::path(get, path = "/loan-requests", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<LoanRequest>)))]
pub async fn open(current: CurrentAccount) -> Result<Json<Vec<LoanRequest>>, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    // SQL: persona e categoria dalle loro tabelle, date del contratto
    let rows = crate::sql::query_built(&format!(
        "{REQUESTS} where r.status = 'open' order by r.created_at"
    ))
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanRequestDecision {
    /// `fulfilled` o `rejected`.
    pub status: String,
    pub note: Option<String>,
}

/// Segna la richiesta come evasa o rifiutata, con una nota per la famiglia. Permesso `loan.manage`.
#[utoipa::path(post, path = "/loan-requests/{loan_request}/decision", tag = "inventory", params(("loan_request" = Uuid, Path)),
    request_body = LoanRequestDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn decide(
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
    current.authorize(InventoryPolicy::lend, ()).await?;
    let open = models::LoanRequest::query()
        .filter(models::LoanRequest::id.eq(id) & models::LoanRequest::status.eq("open"));
    let done = update!(open {
        status: &d.status,
        decision_note: note.map(str::to_owned),
        decided_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
