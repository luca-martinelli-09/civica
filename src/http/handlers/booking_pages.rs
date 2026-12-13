//! Le prenotazioni a pagine per la segreteria, coi filtri e l'ordine delle colonne.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::booking_lists::{self, BookingPage, PagedQuery};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::BookingPolicy;
use crate::pagination::PageQuery;

/// Le prenotazioni di un periodo a pagine, coi filtri e l'ordine delle colonne, per la pagina
/// della segreteria. Permesso `payment.record`.
#[utoipa::path(get, path = "/bookings/paged", tag = "bookings", params(PagedQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = BookingPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PagedQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<BookingPage>> {
    current.authorize(BookingPolicy::manage, ()).await?;
    Ok(Json(
        booking_lists::page(&current.tenant.default_locale, &q, &page).await?,
    ))
}
