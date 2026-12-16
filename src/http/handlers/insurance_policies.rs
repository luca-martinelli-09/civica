//! Polizze dell'ente, con cosa coprono.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::StaffPolicy;
use crate::support::time::to_naive;

pub use crate::actions::data::insurance_policies::InsurancePolicy;

/// Le polizze dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/insurance-policies", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<InsurancePolicy>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InsurancePolicy>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    let rows = crate::actions::data::insurance_policies::list().await?;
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
    let id: Uuid = crate::actions::data::insurance_policies::insert(
        p.legal_entity_id,
        p.insurer.trim(),
        p.number.trim(),
        serde_json::json!(p.covers),
        to_naive(p.valid_from),
        to_naive(p.valid_to),
        p.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
    )
    .await
    .map_err(invalid)?;
    Ok(Created(Saved { id }))
}

/// Un vincolo violato è un dato sbagliato (`staff.invalid`).
fn invalid(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => {
            AppError::StaffInvalid("compagnia, numero, coperture e periodo".into())
        }
        _ => e.into(),
    }
}

/// Modifica una polizza, con il modulo della registrazione. Permesso `staff.manage`.
#[utoipa::path(put, path = "/insurance-policies/{policy}", tag = "staff", params(("policy" = Uuid, Path)),
    request_body = InsurancePolicyInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<InsurancePolicyInput>,
) -> laravel::Result<NoContent> {
    current.authorize(StaffPolicy::manage, ()).await?;
    let done = crate::actions::data::insurance_policies::update(
        id,
        p.legal_entity_id,
        p.insurer.trim(),
        p.number.trim(),
        serde_json::json!(p.covers),
        to_naive(p.valid_from),
        to_naive(p.valid_to),
        p.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
    )
    .await
    .map_err(invalid)?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Elimina una polizza. Permesso `staff.manage`.
#[utoipa::path(delete, path = "/insurance-policies/{policy}", tag = "staff", params(("policy" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(StaffPolicy::manage, ()).await?;
    if crate::actions::data::insurance_policies::delete(id).await? == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
