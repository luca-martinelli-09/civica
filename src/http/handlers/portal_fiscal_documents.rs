//! Ricevute e note di credito della famiglia, in PDF.

use axum::response::Response;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::family;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::sql::Fetch as _;

/// PDF di una ricevuta o nota di credito della famiglia: pagata da chi accede o su rate della sua
/// famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/documents/{document}/pdf", tag = "portal", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF/A", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    let people: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    // SQL: chi ha pagato o di chi sono gli addebiti, con `exists` annidati e l'array della famiglia
    let ours: bool = crate::sql::query(
        "select exists (
             select 1 from fiscal_document d join payment p on p.tenant_id = d.tenant_id and p.id = d.payment_id
             where d.id = $1 and (p.payer_person_id = any($2)
                   or exists (select 1 from payment_allocation pa
                              join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                              join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                              where pa.payment_id = p.id and c.person_id = any($2))))",
    )
    .bind(id)
    .bind(&people).scalar_one()
    .await?;
    if !ours {
        return Err(AppError::NotFound.into());
    }
    Ok(crate::actions::receipts::document_pdf(&state, id).await?)
}
