//! Il PDF di un documento emesso, ricomposto dalla sua versione del modello e dai suoi dati.

use axum::response::Response;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_templates::file;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::layouts::{Layout, compose};
use crate::models;
use crate::pdf;
use crate::permissions::PERSON_READ;
use crate::support::time::to_utc;

/// PDF di un documento emesso, ricomposto dalla sua versione del modello e dai suoi dati.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/issued-documents/{issued_document}/pdf", tag = "documents", params(("issued_document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF (la segreteria, o la persona intestataria e la sua famiglia)", content_type = "application/pdf"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    // la segreteria, o la persona (e la sua famiglia) a cui il documento è intestato
    if !crate::permissions::has(current.id, PERSON_READ).await? {
        let family: Vec<Uuid> = crate::actions::portal::family(current.person_id)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect();
        let ours = models::IssuedDocument::query()
            .filter(models::IssuedDocument::id.eq(id))
            .filter(models::IssuedDocument::person_id.is_in(&family))
            .exists()
            .await?;
        if !ours {
            return Err(AppError::NotFound.into());
        }
    }
    let doc = models::IssuedDocument::query()
        .with(models::IssuedDocument::document_template)
        .filter(models::IssuedDocument::id.eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (data, issued_at) = (doc.data, to_utc(doc.issued_at));
    let template = &*doc.document_template;
    let (html, own_paper, parent, code) = (
        &template.html,
        &template.paper,
        &template.parent_code,
        &template.code,
    );
    // i template com'erano quando il documento è stato emesso
    let source = Layout {
        code,
        html,
        paper: own_paper.as_deref(),
        parent: parent.as_deref(),
    };
    let (page, format) = compose(source, &data, Some(issued_at)).await?;
    let bytes = pdf::render(state.pdf_service.as_deref(), page, format, false).await?;
    let verification = data["document"]["verification_code"]
        .as_str()
        .unwrap_or_default();
    Ok(file(
        bytes,
        "application/pdf",
        Some(format!(
            "attachment; filename=\"{code}-{verification}.pdf\""
        )),
    )?)
}
