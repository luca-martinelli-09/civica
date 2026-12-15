//! Le serie dei documenti fiscali di un periodo, per il commercialista: totali e numeri mancanti.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::fiscal_register::{FiscalSeries, series};
use crate::auth::CurrentAccount;
use crate::http::Query;
use crate::models::PaymentPolicy;
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FiscalSeriesQuery {
    /// Solo le serie di questa entità.
    #[param(nullable)]
    pub legal_entity_id: Option<Uuid>,
    #[param(value_type = NaiveDate)]
    pub from: laravel::time::civil::Date,
    #[param(value_type = NaiveDate)]
    pub to: laravel::time::civil::Date,
}

/// Ricevute, fatture e note di credito del periodo per serie, col controllo che i numeri siano
/// progressivi e senza buchi. Permesso `payment.record`.
#[utoipa::path(get, path = "/fiscal/series", tag = "money", params(FiscalSeriesQuery),
    security(("session" = [])), responses((status = 200, body = Vec<FiscalSeries>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<FiscalSeriesQuery>,
) -> laravel::Result<Json<Vec<FiscalSeries>>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Json(
        series(q.legal_entity_id, to_naive(q.from), to_naive(q.to)).await?,
    ))
}
