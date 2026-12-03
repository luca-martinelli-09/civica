//! I beni in consegna a chi accede e ai figli, dal portale.

use laravel::http::Json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::http::handlers::asset_loans::{LOANS, Loan};
use crate::models::Enrollment;
use crate::sql::Fetch as _;

/// I beni in consegna a chi accede e ai figli. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-loans", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Loan>>> {
    let family: Vec<Uuid> = crate::actions::portal::family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    // SQL: la stessa lettura dell'elenco (`LOANS`)
    let rows = crate::sql::query_built(&format!(
        "select * from ({LOANS}) x where x.person_id = any($3) and x.returned_on is null order by x.starts_on"
    ))
    .bind(&current.tenant.default_locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .bind(&family).all()
    .await?;
    Ok(Json(rows))
}
