//! I beni in consegna a chi accede e ai figli, dal portale.

use laravel::http::Json;
use uuid::Uuid;

use crate::actions::data::asset_loans::Loan;
use crate::auth::CurrentAccount;

/// I beni in consegna a chi accede e ai figli. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-loans", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Loan>>> {
    let family: Vec<Uuid> = crate::actions::portal::family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let mut rows =
        crate::actions::data::portal_asset_loans::open_of(&current.tenant.default_locale, &family)
            .await?;
    // appunti e avvisi sono della segreteria
    for loan in &mut rows {
        loan.note = None;
        loan.alerts = Default::default();
    }
    Ok(Json(rows))
}
