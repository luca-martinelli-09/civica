//! L'archivio zip dei PDF/A di più documenti fiscali.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ArchiveQuery {
    /// Gli id dei documenti, separati da virgole (al massimo 100).
    pub ids: String,
}

/// I PDF/A di più documenti fiscali in un unico zip, per scaricare le ricevute scelte in prima
/// nota o nella scheda. Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal-documents/archive", tag = "money", params(ArchiveQuery),
    security(("session" = [])),
    responses((status = 200, description = "zip dei PDF/A", content_type = "application/zip"),
              (status = 400, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<ArchiveQuery>,
) -> Result<Response, AppError> {
    use axum::response::IntoResponse as _;
    use std::io::Write as _;

    current.authorize(PaymentPolicy::view_any, ()).await?;
    let ids: Vec<Uuid> = q
        .ids
        .split(',')
        .map(|id| id.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| AppError::PaymentInvalid("documenti non validi".into()))?;
    if ids.is_empty() || ids.len() > 100 {
        return Err(AppError::PaymentInvalid("da 1 a 100 documenti".into()));
    }
    let zipped = |e: zip::result::ZipError| AppError::Internal(e.to_string());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let mut names = std::collections::HashSet::new();
    for id in ids {
        let (bytes, name) = crate::actions::receipts::document_file(&state, id).await?;
        // due documenti di tipo diverso possono avere lo stesso numero...
        let name = if names.insert(name.clone()) {
            name
        } else {
            format!("{id}-{name}")
        };
        zip.start_file(name, options).map_err(zipped)?;
        zip.write_all(&bytes)
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }
    let bytes = zip.finish().map_err(zipped)?.into_inner();
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "application/zip"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"ricevute.zip\"",
            ),
        ],
        bytes,
    )
        .into_response())
}
