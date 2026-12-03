//! Le prenotazioni di uno spazio come file.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::bookings::{bookings_table, space_name};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, BookingPolicy};
use crate::support::time::to_utc;
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BookingsExport {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    /// `csv` (predefinito), `xlsx` o `pdf`.
    #[param(inline, nullable)]
    pub format: Option<FileFormat>,
}

/// Le prenotazioni di uno spazio in un periodo come file, con le risposte al modulo: una riga per
/// partecipante se lo spazio li chiede. Permesso `payment.record`.
#[utoipa::path(get, path = "/spaces/{space}/bookings/export", tag = "bookings", params(("space" = Uuid, Path), BookingsExport),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"), (status = 404, body = ErrorBody)))]
pub async fn export(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(space): Params<Uuid>,
    Query(q): Query<BookingsExport>,
) -> Result<Response, AppError> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let table = bookings_table(
        &current.tenant.default_locale,
        space,
        to_utc(q.from),
        to_utc(q.to),
    )
    .await?;
    let name = space_name(
        &models::Space::find_or_fail(space).await?,
        &current.tenant.default_locale,
    );
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            &format!("Prenotazioni · {name}"),
        )
        .await
}
