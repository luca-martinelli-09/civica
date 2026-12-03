//! I rimborsi spese dello staff (documentati o autocertificati), approvati dal tesoriere e pagati
//! nella distinta dei compensi.

use chrono::NaiveDate;
use laravel::db;
use laravel::http::Json;
use laravel::prelude::Query;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models;
use crate::permissions::{PERSON_READ, has};
use crate::support::time::to_naive;

#[derive(Serialize, utoipa::ToSchema)]
pub struct ExpenseClaim {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    /// `documented` o `self_certified`.
    pub kind: String,
    pub description: String,
    pub amount_cents: i64,
    pub incurred_on: NaiveDate,
    /// `submitted`, `approved`, `rejected`.
    pub status: String,
    pub rejection_reason: Option<String>,
    pub paid: bool,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ClaimQuery {
    #[param(nullable)]
    pub status: Option<String>,
    #[param(nullable)]
    pub person_id: Option<Uuid>,
}

/// I rimborsi spese. Permesso `person.read`, oppure i propri.
#[utoipa::path(get, path = "/expense-claims", tag = "staff", params(ClaimQuery), security(("session" = [])),
    responses((status = 200, body = Vec<ExpenseClaim>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ClaimQuery>,
) -> laravel::Result<Json<Vec<ExpenseClaim>>> {
    // senza permesso si vedono solo i propri
    let person = if has(current.id, PERSON_READ).await? {
        q.person_id
    } else {
        Some(current.person_id)
    };
    use models::ExpenseClaim as Claim;
    let rows = Claim::query()
        .filter(q.status.as_deref().map(|s| Claim::status.eq(s)))
        .filter(person.map(|p| Claim::person_id.eq(p)))
        .order_by(db::raw!("status = 'submitted'").desc())
        .order_by(Claim::incurred_on.desc())
        .with(Claim::person)
        .get()
        .await?
        .into_iter()
        .map(|c| ExpenseClaim {
            person_name: format!("{} {}", c.person.first_name, c.person.last_name),
            id: c.id,
            legal_entity_id: c.legal_entity_id,
            person_id: c.person_id,
            kind: c.kind,
            description: c.description,
            amount_cents: c.amount_cents,
            incurred_on: to_naive(c.incurred_on),
            status: c.status,
            rejection_reason: c.rejection_reason,
            paid: c.payout_batch_id.is_some(),
        })
        .collect();
    Ok(Json(rows))
}
