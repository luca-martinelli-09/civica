//! Verifica pubblica di un documento dal codice stampato nel QR.

use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;

use crate::error::{AppError, ErrorBody};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Verification {
    /// `receipt`, `credit_note` o `document`.
    pub kind: String,
    pub title: String,
    pub issued_on: NaiveDate,
    pub issuer: String,
    /// Importo, per le ricevute.
    pub total_cents: Option<i64>,
}

/// Verifica pubblica di un documento dal suo codice (il QR stampato): dice chi l'ha emesso, quando
/// e per quanto, senza dati delle persone. Nessun accesso richiesto.
#[utoipa::path(get, path = "/public/documents/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = Verification), (status = 404, body = ErrorBody)))]
pub async fn show(
    _tenant: crate::tenancy::Tenant,
    Params(code): Params<String>,
) -> laravel::Result<Json<Verification>> {
    let found = crate::actions::data::public_documents::find(&code.trim().to_uppercase()).await?;
    let (kind, title, issued_on, issuer, total_cents) = found.ok_or(AppError::NotFound)?;
    Ok(Json(Verification {
        kind,
        title,
        issued_on,
        issuer,
        total_cents,
    }))
}
