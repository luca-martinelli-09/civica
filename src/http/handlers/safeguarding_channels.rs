//! A chi si può segnalare: le entità con un responsabile in carica.

use laravel::http::Json;

use crate::auth::CurrentAccount;

pub use crate::actions::data::safeguarding_channels::ReportChannel;

/// A chi si può segnalare: le entità con un responsabile in carica. Basta l'accesso.
#[utoipa::path(get, path = "/portal/safeguarding", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<ReportChannel>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ReportChannel>>> {
    let rows = crate::actions::data::safeguarding_channels::list(current.person_id).await?;
    Ok(Json(rows))
}
