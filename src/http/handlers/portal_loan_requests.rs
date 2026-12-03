//! Richieste di un bene dal portale: la famiglia chiede, per sé o per un figlio, un bene di una
//! categoria (lo strumento, la divisa) con una nota; la segreteria la vede fra le richieste aperte
//! e la segna come evasa (dopo aver fatto la consegna) o rifiutata, con una nota che la famiglia
//! legge nel portale.

use crate::sql::Fetch as _;
use laravel::http::{Created, Json};
use laravel::model::create;
use laravel::prelude::Valid;
use uuid::Uuid;

use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::loan_requests::{LoanRequest, REQUESTS};
use crate::http::handlers::structure::Saved;
use crate::models::{self, AssetCategory};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<LoanRequestInput>,
) -> laravel::Result<Created<Saved>> {
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > 1000) {
        return Err(invalid("nota troppo lunga").into());
    }
    crate::actions::portal::visible(current.person_id, r.person_id).await?;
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
        return Err(invalid("c'è già una richiesta aperta").into());
    }
    let request = create!(models::LoanRequest {
        person_id: r.person_id,
        asset_category_id: category,
        note: note.map(str::to_owned),
        requested_by_account_id: current.id,
    })
    .await?;
    Ok(Created(Saved { id: request.id }))
}

/// Le richieste della famiglia, con l'esito. Basta l'accesso.
#[utoipa::path(get, path = "/portal/loan-requests", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<LoanRequest>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<LoanRequest>>> {
    let family: Vec<Uuid> = crate::actions::portal::family(current.person_id)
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
