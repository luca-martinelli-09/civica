//! Fatture (con le note di credito elettroniche), bozze e preventivi in un solo elenco a pagine,
//! per la pagina «Fatture e preventivi»: filtri, ordine e conteggio dall'API. Gli elenchi interi
//! (`/invoices`, `/invoice-drafts`, `/estimates`) restano per chi li usa.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::invoices::InvoiceLine;
use crate::actions::ledger::one_of;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;
use crate::pagination::PageQuery;

pub use crate::actions::data::billing_documents::{
    BillingDocumentQuery, BillingDocumentRow, BillingRecipient, DocumentRef,
};

/// Una pagina dei documenti, con la somma e i destinatari.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BillingDocumentPage {
    pub items: Vec<BillingDocumentRow>,
    /// Documenti in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Somma degli importi di tutti i filtrati (le note di credito tolgono).
    pub total_cents: i64,
    /// I destinatari di tutti i documenti, per nome: le scelte del filtro.
    pub recipients: Vec<BillingRecipient>,
}

/// Fatture, note di credito elettroniche, bozze e preventivi a pagine, coi filtri e l'ordine delle
/// colonne. Permesso `person.read`.
#[utoipa::path(get, path = "/billing-documents", tag = "money", params(BillingDocumentQuery, PageQuery),
    security(("session" = [])),
    responses((status = 200, body = BillingDocumentPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<BillingDocumentQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<BillingDocumentPage>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    one_of(
        q.kind.as_deref(),
        &["invoice", "credit_note", "draft", "estimate"],
    )?;
    one_of(
        q.status.as_deref(),
        &[
            "issued", "draft", "open", "accepted", "rejected", "invoiced",
        ],
    )?;
    let order =
        crate::actions::data::billing_documents::ordering(q.sort.as_deref()).ok_or_else(|| {
            laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
        })?;
    let (items, (total, total_cents)) =
        crate::actions::data::billing_documents::page(&q, &page, order).await?;
    let recipients = crate::actions::data::billing_documents::recipients().await?;
    Ok(Json(BillingDocumentPage {
        items,
        total,
        page: page.page(),
        per_page: page.per_page(),
        total_cents,
        recipients,
    }))
}

/// Le righe di un documento e i documenti collegati.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BillingDocumentLines {
    pub lines: Vec<InvoiceLine>,
    pub references: Vec<DocumentRef>,
}

/// Righe e collegamenti di una fattura o nota di credito elettronica (`fiscal_document`), di una
/// bozza (`invoice_draft`) o di un preventivo (`estimate`). Permesso `person.read`.
#[utoipa::path(get, path = "/billing-documents/{kind}/{id}/lines", tag = "money",
    params(("kind" = String, Path, description = "`fiscal_document`, `invoice_draft` o `estimate`"), ("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = BillingDocumentLines), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn lines(
    current: CurrentAccount,
    Params((kind, id)): Params<(String, Uuid)>,
) -> laravel::Result<Json<BillingDocumentLines>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let lines = crate::actions::data::billing_documents::lines(&kind, id).await?;
    let references = crate::actions::data::billing_documents::references(&kind, id).await?;
    Ok(Json(BillingDocumentLines { lines, references }))
}
