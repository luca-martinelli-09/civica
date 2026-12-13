//! Incassi per sezione di un periodo, anche come file, e la quadratura con atteso, ricevute,
//! storni e rimborsi. Il calcolo per sezione è in `actions::section_revenue`.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use chrono::NaiveDate;
use uuid::Uuid;

use crate::actions::section_revenue::{SectionRevenue, rows};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::PaymentPolicy;
use crate::support::time::to_naive;
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RevenueQuery {
    pub legal_entity_id: Uuid,
    /// Incassi ricevuti da questo giorno…
    #[param(value_type = NaiveDate)]
    pub from: laravel::time::civil::Date,
    /// …a questo, compreso.
    #[param(value_type = NaiveDate)]
    pub to: laravel::time::civil::Date,
    /// `csv` (predefinito), `xlsx` o `pdf`; solo per l'esportazione.
    #[param(inline, nullable)]
    pub format: Option<FileFormat>,
}

pub(crate) async fn compute(
    current: &CurrentAccount,
    legal_entity_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<SectionRevenue>, AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let out = rows(&current.tenant.default_locale, legal_entity_id, from, to).await?;
    Ok(out)
}

/// Incassi di un periodo divisi per sezione. Permesso `payment.record`.
#[utoipa::path(get, path = "/revenue/by-section", tag = "money", params(RevenueQuery),
    security(("session" = [])), responses((status = 200, body = Vec<SectionRevenue>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<RevenueQuery>,
) -> laravel::Result<Json<Vec<SectionRevenue>>> {
    let rows = compute(
        &current,
        q.legal_entity_id,
        to_naive(q.from),
        to_naive(q.to),
    )
    .await?;
    Ok(Json(rows))
}
