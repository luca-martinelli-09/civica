//! Gli spazi che si prenotano senza accesso.

use laravel::http::Json;
use laravel::prelude::Query;

use crate::actions::bookings::{BookableSpace, bookable_spaces};
use crate::http::handlers::bookable_spaces::OnlySpace;
use crate::tenancy::Tenant;

/// Gli spazi che si prenotano senza accesso; un nascosto solo chiesto per codice. Senza accesso.
#[utoipa::path(get, path = "/public/bookable-spaces", tag = "bookings", params(OnlySpace),
    responses((status = 200, body = Vec<BookableSpace>)))]
pub async fn index(
    tenant: Tenant,
    Query(q): Query<OnlySpace>,
) -> laravel::Result<Json<Vec<BookableSpace>>> {
    let rows = bookable_spaces(&tenant.default_locale, true, q.space.as_deref(), false).await?;
    Ok(Json(rows))
}
