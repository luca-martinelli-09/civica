//! I preventivi letti come li mostra l'API, e il loro PDF (pagina e invio per email).

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::invoices::InvoiceLine;
use crate::error::AppError;
use crate::models;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Estimate {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// Il destinatario, persona o organizzazione.
    pub party_id: Uuid,
    /// Il nome del destinatario.
    pub party_name: Option<String>,
    /// Vuota se il destinatario è una persona.
    pub organization_id: Option<Uuid>,
    pub number: String,
    pub issued_on: NaiveDate,
    pub valid_until: Option<NaiveDate>,
    #[sqlx(json)]
    pub lines: Vec<InvoiceLine>,
    pub notes: Option<String>,
    pub total_cents: i64,
    /// `open`, `accepted`, `rejected`, `invoiced`.
    pub status: String,
    pub invoice_id: Option<Uuid>,
    /// Numero della fattura che ne è nata.
    pub invoice_number: Option<String>,
    /// L'ultimo invio per email: quando e a chi.
    pub emailed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub emailed_to: Option<String>,
}

pub const ESTIMATES: &str = "select x.id, x.legal_entity_id, x.party_id,
            (select s.display_name from party s where s.id = x.party_id) as party_name, x.organization_id,
            'P' || document_label('', x.year, x.number) as number, x.issued_on, x.valid_until,
            x.lines, x.notes, x.total_cents, x.status, x.invoice_id,
            (select document_label(d.series, d.year, d.number) from fiscal_document d where d.id = x.invoice_id) as invoice_number,
            m.sent_at at time zone 'UTC' as emailed_at, m.recipient as emailed_to
     from estimate x
     left join lateral (select e.sent_at, e.recipient from document_email e where e.estimate_id = x.id
                        order by e.sent_at desc limit 1) m on true";

pub async fn one(id: Uuid) -> Result<Estimate, AppError> {
    // SQL: numero mostrato e numero della fattura collegata (sottoquery), come nell'elenco
    crate::sql::query_built(&format!("{ESTIMATES} where x.id = $1"))
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)
}

const ESTIMATE_HTML: &str = include_str!("../../templates/estimate.html");

/// Il PDF del preventivo sulla carta intestata dell'entità, col nome del file.
pub async fn file(
    state: &AppState,
    tenant: &crate::tenancy::Tenant,
    id: Uuid,
) -> Result<(Vec<u8>, String), AppError> {
    let (page, name) = page(tenant, id).await?;
    Ok((page.render(state.pdf_service.as_deref()).await?, name))
}

/// La pagina del preventivo sulla carta intestata dell'entità, col nome del file.
pub async fn page(
    tenant: &crate::tenancy::Tenant,
    id: Uuid,
) -> Result<(crate::pdf::Page, String), AppError> {
    let e = one(id).await?;
    let mut data = crate::actions::document_templates::context_for(
        tenant,
        "estimate",
        None,
        Some(e.legal_entity_id),
        "",
    )
    .await?;
    let recipient = match e.organization_id {
        Some(id) => {
            let o = models::Organization::find(id)
                .await?
                .ok_or(AppError::NotFound)?;
            json!({"name": o.name, "tax_code": o.tax_code, "vat_number": o.vat_number,
                   "address": o.address})
        }
        None => {
            let p = models::Person::find(e.party_id)
                .await?
                .ok_or(AppError::NotFound)?;
            let address = format!(
                "{}, {} {}",
                p.street.unwrap_or_default(),
                p.postal_code.unwrap_or_default(),
                p.city.unwrap_or_default()
            )
            .trim_matches([',', ' '])
            .to_owned();
            json!({"name": format!("{} {}", p.first_name, p.last_name), "tax_code": p.tax_code,
                   "vat_number": null, "address": address})
        }
    };
    let lines: Vec<serde_json::Value> = e
        .lines
        .iter()
        .map(|l| {
            json!({"description": l.description, "quantity": l.quantity, "unit": l.unit_cents,
                   "amount": l.quantity * l.unit_cents, "vat": l.vat_nature.clone().unwrap_or_else(|| format!("{}%", l.vat_rate.to_f64().unwrap_or_default()))})
        })
        .collect();
    let taxable: i64 = e.lines.iter().map(|l| l.quantity * l.unit_cents).sum();
    data["estimate"] = json!({"number": e.number, "date": e.issued_on.to_string(),
        "valid_until": e.valid_until.map(|d| d.to_string()), "notes": e.notes, "lines": lines,
        "taxable": taxable, "vat": e.total_cents - taxable, "total": e.total_cents});
    data["recipient"] = recipient;
    let (html, paper) = crate::layouts::on_letterhead(ESTIMATE_HTML, &data, None).await?;
    Ok((
        crate::pdf::Page {
            html,
            paper,
            pdfa: false,
        },
        format!("preventivo-{}.pdf", e.number.replace('/', "-")),
    ))
}
