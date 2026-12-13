//! L'XML FatturaPA di una fattura o della sua nota di credito, col nome che vuole lo SdI.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::invoices::fattura_pa;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

/// L'XML FatturaPA della fattura o della sua nota di credito (TD04), col nome che vuole lo SdI. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices/{invoice}/xml", tag = "money", params(("invoice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "XML FatturaPA", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let data = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(id))
        .filter(
            models::FiscalDocument::kind.eq("invoice")
                | models::FiscalDocument::series.eq(crate::actions::invoices::CREDIT_NOTE_SERIES),
        )
        .first()
        .await?
        .and_then(|d| d.data)
        .ok_or(AppError::NotFound)?;
    let xml = fattura_pa(&data).map_err(AppError::Internal)?;
    let name = format!(
        "IT{}_{}.xml",
        data["issuer"]["tax_code"].as_str().unwrap_or_default(),
        data["invoice"]["progressive"].as_str().unwrap_or_default()
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/xml".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        xml,
    )
        .into_response())
}
