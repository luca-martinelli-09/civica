//! Riepilogo per il 730 di chi paga: le detrazioni dell'anno e il documento emesso dal modello
//! `riepilogo-730`.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::fiscal::{DeductionSummary, summary, year_or_last};
use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SummaryQuery {
    /// Anno delle ricevute (predefinito: l'anno scorso, quello della dichiarazione).
    #[param(nullable)]
    pub year: Option<i16>,
}

/// Riepilogo delle detrazioni di chi paga, per anno: per i 730. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/tax-summary", tag = "money", params(("person" = Uuid, Path), SummaryQuery),
    security(("session" = [])), responses((status = 200, body = Vec<DeductionSummary>)))]
pub async fn show(
    current: CurrentAccount,
    payer: crate::models::Person,
    Query(q): Query<SummaryQuery>,
) -> laravel::Result<Json<Vec<DeductionSummary>>> {
    let payer = payer.id;
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = summary(
        "p.payer_person_id = $1",
        Some(payer),
        year_or_last(q.year),
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}
