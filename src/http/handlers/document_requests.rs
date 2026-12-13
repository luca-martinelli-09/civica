//! Richieste di documenti dal portale (analisi §17.8): la famiglia chiede un attestato di frequenza
//! per un'iscrizione viva, o il riepilogo per il 730 di un anno (delle spese pagate da chi chiede);
//! la segreteria lo approva e il PDF nasce dal suo modello (`attestato-frequenza`, `riepilogo-730`)
//! con il QR della verifica pubblica, o lo respinge con un motivo. Chi ha chiesto riceve un'email.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::DocumentRequestPolicy;
use crate::pagination::{Page, PageQuery};

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::RequestInvalid(why.into())
}

pub use crate::actions::data::document_requests::{DocumentRequest, DocumentRequestSort};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DocumentRequestQuery {
    /// `requested`, `approved`, `rejected`; senza, tutte.
    #[param(nullable)]
    pub status: Option<String>,
    /// `attendance` o `tax_summary`.
    pub kind: Option<String>,
    /// Cerca nel nome della persona (ogni parola).
    pub q: Option<String>,
    /// Richieste dal giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Richieste fino al giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Ordine; predefinito: quelle in attesa per prime, poi le più recenti.
    #[param(nullable, inline)]
    pub sort: Option<DocumentRequestSort>,
}

/// Le richieste di documenti, a pagine. Permesso `person.read`.
#[utoipa::path(get, path = "/document-requests", tag = "documents", params(DocumentRequestQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<DocumentRequest>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<DocumentRequestQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<DocumentRequest>>> {
    current
        .authorize(DocumentRequestPolicy::view_any, ())
        .await?;
    let day = |d: Option<laravel::time::civil::Date>| d.map(crate::support::time::to_naive);
    let (rows, total) = crate::actions::data::document_requests::list(
        &current.tenant.default_locale,
        &crate::actions::data::document_requests::DocumentRequestFilters {
            status: q.status.as_deref(),
            kind: q.kind.as_deref(),
            q: q.q.as_deref(),
            from: day(q.from),
            to: day(q.to),
            sort: q.sort,
        },
        &page,
    )
    .await?;
    Ok(Json(page.wrap(rows, total)))
}
