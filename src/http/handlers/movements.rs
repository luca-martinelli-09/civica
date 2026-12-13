//! La prima nota (analisi M12): i movimenti di tutte le origini, filtrabili ed esportabili, e la
//! classificazione con tag e centri di costo. La lettura dei movimenti è in `actions::ledger`.

use crate::http::Query;
use axum::response::Response;
use laravel::http::{IntoResponse as _, Json};
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::ledger::{MovementPage, MovementQuery, movements_page, movements_table};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::LedgerPolicy;
use crate::pagination::PageQuery;
use crate::support::time::to_naive;

/// La prima nota, filtrabile per periodo, entità, conto, tag, centro di costo, tipo e testo; in
/// Excel per il commercialista (il file ha sempre tutti i filtrati, senza pagine). Permesso
/// `ledger.manage`.
#[utoipa::path(get, path = "/movements", tag = "ledger", params(MovementQuery, PageQuery), security(("session" = [])),
    responses((status = 200, description = "La pagina in JSON; con `format` il file di tutti i filtrati",
               content((MovementPage = "application/json"), (Vec<u8> = "application/octet-stream"))),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<MovementQuery>,
    Query(page): Query<PageQuery>,
) -> Result<Response, AppError> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let Some(format) = q.format else {
        let rows = movements_page(&current.tenant.default_locale, &q, &page).await?;
        return Ok(Json(rows).into_response().into_http());
    };
    let table = movements_table(&current.tenant.default_locale, &q).await?;
    let period = match (q.from, q.to) {
        (Some(f), Some(t)) => format!(
            "{} – {}",
            to_naive(f).format("%d/%m/%Y"),
            to_naive(t).format("%d/%m/%Y")
        ),
        _ => String::new(),
    };
    table
        .download(
            format,
            state.pdf_service.as_deref(),
            &format!("Prima nota {period}"),
        )
        .await
}

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct MovementRef {
    pub source: String,
    pub source_id: Uuid,
}
