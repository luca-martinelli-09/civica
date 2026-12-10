//! Fatture elettroniche: emissione e XML FatturaPA. Numerazione, controlli e tracciato in
//! `actions::invoices`.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::invoices::{Invoice, InvoiceInput, create, fattura_pa};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

/// Emette una fattura elettronica a un'organizzazione. Permesso `payment.record`.
#[utoipa::path(post, path = "/invoices", tag = "money", request_body = InvoiceInput, security(("session" = [])),
    responses((status = 201, body = Invoice), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(i): Valid<InvoiceInput>,
) -> laravel::Result<Created<Invoice>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let invoice = create(i).await?;
    Ok(Created(invoice))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InvoiceSummary {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub number: String,
    pub issued_on: NaiveDate,
    pub total_cents: i64,
    /// Il destinatario in anagrafica; vuoto per le fatture di prima dell'anagrafica unica.
    pub party_id: Option<Uuid>,
    /// Il nome del destinatario, dalla scheda o dalla copia sulla fattura.
    pub party_name: Option<String>,
    /// Il preventivo da cui è nata.
    pub estimate_id: Option<Uuid>,
}

/// Tutte le fatture dell'ente, dalle più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<InvoiceSummary>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InvoiceSummary>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: nome dalla scheda o dalla copia del destinatario nel jsonb
    let rows = crate::sql::query(
        "select d.id, d.legal_entity_id, d.year || '/' || lpad(d.number::text, 4, '0') as number,
                d.issued_on, d.total_cents, d.recipient_party_id as party_id,
                coalesce(p.display_name, d.recipient ->> 'name') as party_name,
                (select x.id from estimate x where x.invoice_id = d.id limit 1) as estimate_id
         from fiscal_document d
         left join party p on p.id = d.recipient_party_id
         where d.kind = 'invoice'
         order by d.issued_on desc, d.year desc, d.number desc",
    )
    .all()
    .await?;
    Ok(Json(rows))
}

/// L'XML FatturaPA della fattura, col nome che vuole lo SdI. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices/{invoice}/xml", tag = "money", params(("invoice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "XML FatturaPA", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn xml(current: CurrentAccount, Params(id): Params<Uuid>) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let data = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(id))
        .filter(models::FiscalDocument::kind.eq("invoice"))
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
