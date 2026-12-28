//! I documenti di più record in un solo PDF: si chiede, si segue l'avanzamento e si scarica
//! (`document_bundle_files`).

use axum::http::HeaderMap;
use laravel::http::{Created, Json};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::actions::batch::SkippedItem;
use crate::actions::document_bundles::{self, BundleItem};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::structure::Saved;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentBundleInput {
    /// I record, nell'ordine di stampa (al massimo 500).
    pub items: Vec<BundleItem>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DocumentBundleStatus {
    pub id: Uuid,
    /// `queued` (in preparazione), `done`, `failed`.
    pub status: String,
    pub total: usize,
    /// I record già passati, saltati compresi.
    pub processed: i32,
    /// I record senza documento, col perché; completo quando `status` è `done`.
    pub skipped: Vec<SkippedItem>,
    /// Il PDF si può scaricare; falso con `done` se nessun record aveva un documento.
    pub ready: bool,
}

/// Prepara in background un solo PDF coi documenti dei record, uno dopo l'altro e ognuno da una pagina
/// nuova. Non emette, non numera e non invia niente: chi non ha un documento si salta. Il PDF resta
/// un giorno. Gli stessi permessi del documento scaricato da solo.
#[utoipa::path(post, path = "/document-bundles", tag = "documents", request_body = DocumentBundleInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`bulk.target_empty`, `bulk.too_many`"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(input): Valid<DocumentBundleInput>,
) -> laravel::Result<Created<Saved>> {
    if state.pdf_service.is_none() {
        return Err(AppError::PdfUnavailable.into());
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let id = document_bundles::queue(&current, &input.items, origin).await?;
    // ogni stampa occupa a lungo il servizio PDF
    crate::guard::at_most(&format!("document-bundle|{}", current.id), 3600, 60).await?;
    Ok(Created(Saved { id }))
}

/// A che punto è la stampa; la vede solo chi l'ha chiesta.
#[utoipa::path(get, path = "/document-bundles/{document_bundle}", tag = "documents",
    params(("document_bundle" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = DocumentBundleStatus), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<DocumentBundleStatus>> {
    let bundle = document_bundles::find(&current, id).await?;
    Ok(Json(DocumentBundleStatus {
        id,
        total: document_bundles::items_of(&bundle)?.len(),
        processed: bundle.processed,
        skipped: serde_json::from_value(bundle.skipped)?,
        ready: bundle.path.is_some(),
        status: bundle.status,
    }))
}
