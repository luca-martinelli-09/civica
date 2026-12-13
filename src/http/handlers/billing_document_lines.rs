//! Le righe di un documento di fatturazione (fattura, nota di credito, bozza o preventivo) e i
//! documenti collegati.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::billing_documents::DocumentRef;
use crate::actions::invoices::InvoiceLine;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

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
pub async fn index(
    current: CurrentAccount,
    Params((kind, id)): Params<(String, Uuid)>,
) -> laravel::Result<Json<BillingDocumentLines>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let lines = crate::actions::data::billing_documents::lines(&kind, id).await?;
    let references = crate::actions::data::billing_documents::references(&kind, id).await?;
    Ok(Json(BillingDocumentLines { lines, references }))
}
