//! Il verbale di consegna in PDF, dal modello `verbale-consegna`.

use axum::response::{IntoResponse, Response};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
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
    let loan = crate::actions::data::asset_loans::find(&current.tenant.default_locale, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, serial, condition) =
        crate::actions::data::asset_loans::pdf_details(id, &current.tenant.default_locale).await?;
    let mut data = crate::actions::document_templates::context_for(
        &current.tenant,
        "loan",
        loan.person_id,
        Some(entity),
        &id.simple().to_string()[..12],
    )
    .await?;
    if loan.person_id.is_none() {
        data["person"] = json!({"full_name": loan.holder_name});
    }
    // un minore: firma il tutore che ne ha la tutela
    let guardian = crate::actions::data::asset_loans::signing_guardian(loan.person_id).await?;
    if let Some(g) = guardian {
        data["guardian"] = json!({ "full_name": g });
    }
    data["loan"] = json!({
        "starts_on": loan.starts_on.to_string(), "kind": loan.kind_label.to_lowercase(), "asset": loan.item,
        "code": loan.code, "serial": serial, "quantity": loan.quantity, "accessories": loan.accessories,
        "condition": condition, "due_on": loan.due_on.map(|d| d.to_string()), "deposit": loan.deposit_cents,
    });
    let (page, paper) = crate::layouts::render_latest("verbale-consegna", &data).await?;
    let bytes = crate::pdf::render(state.pdf_service.as_deref(), page, paper, false).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"verbale-consegna-{}.pdf\"",
                    loan.code.unwrap_or_else(|| "articolo".into())
                ),
            ),
        ],
        bytes,
    )
        .into_response())
}
