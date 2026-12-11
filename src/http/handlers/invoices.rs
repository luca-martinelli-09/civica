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
    /// `invoice` o `credit_note` (nota di credito elettronica, TD04).
    pub kind: String,
    /// Per una nota di credito: la fattura che storna e il suo numero.
    pub related_id: Option<Uuid>,
    pub related_number: Option<String>,
    /// Per una fattura: quanto ne è già stornato con note di credito.
    pub credited_cents: i64,
    /// Le righe del documento.
    #[sqlx(json)]
    pub lines: Vec<crate::actions::invoices::InvoiceLine>,
    /// L'ultimo invio per email: quando e a chi.
    pub emailed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub emailed_to: Option<String>,
}

/// Tutte le fatture emesse dell'ente e le loro note di credito elettroniche, dalle più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<InvoiceSummary>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InvoiceSummary>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: nome dalla scheda o dalla copia del destinatario nel jsonb, fattura collegata e stornato (sottoquery), ultimo invio (`lateral`)
    let rows = crate::sql::query(
        "select d.id, d.legal_entity_id,
                case d.kind when 'invoice' then '' else 'NC' end || d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0') as number,
                d.issued_on, abs(d.total_cents) as total_cents, d.recipient_party_id as party_id,
                coalesce(p.display_name, d.recipient ->> 'name') as party_name,
                (select x.id from estimate x where x.invoice_id = d.id limit 1) as estimate_id,
                d.kind, d.related_document_id as related_id, d.lines,
                (select r.year || '/' || lpad(r.number::text, greatest(4, length(r.number::text)), '0') from fiscal_document r where r.id = d.related_document_id) as related_number,
                coalesce((select -sum(n.total_cents) from fiscal_document n
                          where n.related_document_id = d.id and n.kind = 'credit_note'), 0)::bigint as credited_cents,
                m.sent_at at time zone 'UTC' as emailed_at, m.recipient as emailed_to
         from fiscal_document d
         left join lateral (select e.sent_at, e.recipient from document_email e where e.fiscal_document_id = d.id
                            order by e.sent_at desc limit 1) m on true
         left join party p on p.id = d.recipient_party_id
         where d.kind = 'invoice' or (d.kind = 'credit_note' and d.series = $1)
         order by d.issued_on desc, d.year desc, d.number desc",
    )
    .bind(crate::actions::invoices::CREDIT_NOTE_SERIES)
    .all()
    .await?;
    Ok(Json(rows))
}

/// L'XML FatturaPA della fattura o della sua nota di credito (TD04), col nome che vuole lo SdI. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices/{invoice}/xml", tag = "money", params(("invoice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "XML FatturaPA", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn xml(current: CurrentAccount, Params(id): Params<Uuid>) -> Result<Response, AppError> {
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
