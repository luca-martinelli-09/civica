//! Il verbale di consegna in PDF, dal modello `verbale-consegna`.

use axum::response::{IntoResponse, Response};
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::InventoryPolicy;

/// Il verbale di consegna in PDF, dal modello `verbale-consegna`; per un minore firma il tutore
/// che lo ha in tutela. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans/{asset_loan}/pdf", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let (page, code) = crate::actions::loans::handover_page(&current.tenant, id).await?;
    let bytes = page.render(state.pdf_service.as_deref()).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"verbale-consegna-{}.pdf\"", code),
            ),
        ],
        bytes,
    )
        .into_response())
}
