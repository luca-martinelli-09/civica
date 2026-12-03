//! Il riepilogo per il 730 di chi accede, come pagante.

use chrono::Datelike;
use laravel::http::Json;
use laravel::prelude::Query;

use crate::auth::CurrentAccount;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct YearQuery {
    /// Predefinito l'anno scorso, quello della dichiarazione.
    #[param(nullable)]
    pub year: Option<i16>,
}

/// Riepilogo per il 730 di chi accede, come pagante. Basta l'accesso.
#[utoipa::path(get, path = "/portal/tax-summary", tag = "portal", params(YearQuery), security(("session" = [])),
    responses((status = 200, body = Vec<crate::actions::fiscal::DeductionSummary>)))]
pub async fn show(
    current: CurrentAccount,
    Query(q): Query<YearQuery>,
) -> laravel::Result<Json<Vec<crate::actions::fiscal::DeductionSummary>>> {
    let year = q
        .year
        .unwrap_or_else(|| crate::tenancy::today_offline().year() as i16 - 1);
    let rows = crate::actions::fiscal::summary(
        "p.payer_person_id = $1",
        Some(current.person_id),
        year,
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}
