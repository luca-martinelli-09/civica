//! La tessera di una persona della famiglia in PDF, col QR per la verifica allo sportello.

use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

/// La tessera in PDF dal modello "tessera" dell'ente (formato CR80, per la stampa su PVC), con il
/// QR della verifica. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards/{code}/pdf", tag = "portal",
    params(("person" = Uuid, Path), ("code" = String, Path)), security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params((id, code)): Params<(Uuid, String)>,
) -> laravel::Result<Response> {
    visible(current.person_id, id).await?;
    crate::guard::at_most(&format!("card-pdf|{}", current.id), 600, 20).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let (number, page, paper) =
        crate::actions::membership_cards::page(&current.tenant, id, &code, &origin)
            .await?
            .ok_or(AppError::NotFound)?;
    let bytes = crate::pdf::render(state.pdf_service.as_deref(), page, paper, false).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"tessera-{number}.pdf\""),
            ),
        ],
        bytes,
    )
        .into_response())
}
