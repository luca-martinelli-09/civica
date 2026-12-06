//! Polizze dell'ente, con cosa coprono.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::StaffPolicy;
use crate::support::time::to_naive;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InsurancePolicy {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub insurer: String,
    pub number: String,
    #[sqlx(json)]
    pub covers: Vec<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub note: Option<String>,
    /// Scade entro 30 giorni o è scaduta.
    pub expiring: bool,
}

/// Le polizze dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/insurance-policies", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<InsurancePolicy>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InsurancePolicy>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: `covers` è un jsonb, che i modelli non hanno
    let rows = crate::sql::query(
        "select id, legal_entity_id, insurer, number, covers, valid_from, valid_to, note,
                valid_to < (now() at time zone 'Europe/Rome')::date + 30 as expiring
         from insurance_policy order by valid_to desc",
    )
    .all()
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InsurancePolicyInput {
    pub legal_entity_id: Uuid,
    pub insurer: String,
    pub number: String,
    /// `volunteers`, `members`, `activities`, `third_party`.
    pub covers: Vec<String>,
    #[schema(value_type = NaiveDate)]
    pub valid_from: laravel::time::civil::Date,
    #[schema(value_type = NaiveDate)]
    pub valid_to: laravel::time::civil::Date,
    pub note: Option<String>,
}

/// Registra una polizza. Permesso `staff.manage`.
#[utoipa::path(post, path = "/insurance-policies", tag = "staff", request_body = InsurancePolicyInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(p): Valid<InsurancePolicyInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(StaffPolicy::manage, ()).await?;
    // SQL: `covers` è un jsonb, che i modelli e il query builder non scrivono
    let id: Uuid = crate::sql::query(
        "insert into insurance_policy (legal_entity_id, insurer, number, covers, valid_from, valid_to, note)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(p.legal_entity_id)
    .bind(p.insurer.trim())
    .bind(p.number.trim())
    .bind(serde_json::json!(p.covers))
    .bind(to_naive(p.valid_from))
    .bind(to_naive(p.valid_to))
    .bind(p.note.as_deref().map(str::trim).filter(|n| !n.is_empty())).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => {
            AppError::StaffInvalid("compagnia, numero, coperture e periodo".into())
        }
        _ => e.into(),
    })?;
    Ok(Created(Saved { id }))
}
