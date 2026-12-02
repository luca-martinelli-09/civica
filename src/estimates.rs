//! Preventivi a un'organizzazione: le stesse righe e IVA delle fatture, numerati per entità e anno
//! (`P2026/0001`; non sono documenti fiscali, quindi senza i vincoli della numerazione fiscale),
//! con validità e note. Restano modificabili finché sono aperti; si accettano o si rifiutano, e
//! «Trasforma in fattura» emette la fattura con le stesse righe per la stessa via della fattura
//! (stessi controlli, XML FatturaPA), collegandola al preventivo. Il PDF si compone con la carta
//! intestata dell'entità.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::invoices::{Invoice, InvoiceInput, InvoiceLine, check_lines, total};
use crate::permissions::{PAYMENT_RECORD, PERSON_READ};

fn invalid(why: &str) -> AppError {
    AppError::InvoiceInvalid(why.into())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct EstimateInput {
    pub legal_entity_id: Uuid,
    pub organization_id: Uuid,
    /// Predefinita oggi.
    #[serde(default)]
    pub issued_on: Option<NaiveDate>,
    pub valid_until: Option<NaiveDate>,
    pub lines: Vec<InvoiceLine>,
    pub notes: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Estimate {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub organization_id: Uuid,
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
}

const ESTIMATES: &str = "select x.id, x.legal_entity_id, x.organization_id,
            'P' || x.year || '/' || lpad(x.number::text, 4, '0') as number, x.issued_on, x.valid_until,
            x.lines, x.notes, x.total_cents, x.status, x.invoice_id,
            (select d.year || '/' || lpad(d.number::text, 4, '0') from fiscal_document d where d.id = x.invoice_id) as invoice_number
     from estimate x";

fn check(e: &EstimateInput) -> Result<(), AppError> {
    check_lines(&e.lines)?;
    if e.valid_until
        .zip(e.issued_on)
        .is_some_and(|(until, on)| until < on)
    {
        return Err(invalid("la validità finisce prima della data"));
    }
    if e.notes.as_deref().is_some_and(|n| n.chars().count() > 2000) {
        return Err(invalid("note troppo lunghe"));
    }
    Ok(())
}

async fn one(id: Uuid) -> Result<Estimate, AppError> {
    crate::sql::query_built(&format!("{ESTIMATES} where x.id = $1"))
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)
}

/// Nuovo preventivo. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates", tag = "money", request_body = EstimateInput, security(("session" = [])),
    responses((status = 201, body = Estimate), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn create(
    current: CurrentAccount,
    Json(e): Json<EstimateInput>,
) -> Result<(StatusCode, Json<Estimate>), AppError> {
    check(&e)?;
    current.require(PAYMENT_RECORD).await?;
    let issued_on = match e.issued_on {
        Some(d) => d,
        None => crate::tenancy::today().await?,
    };
    let year = issued_on.year() as i16;
    let number: i32 = crate::sql::query("select next_document_number($1, 'estimate', '', $2)")
        .bind(e.legal_entity_id)
        .bind(year)
        .scalar_one()
        .await
        .map_err(|err| match crate::sql::db_error(&err) {
            Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => err.into(),
        })?;
    let id: Uuid = crate::sql::query(
        "insert into estimate (legal_entity_id, organization_id, year, number, issued_on, valid_until, lines, notes,
                               total_cents, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) returning id",
    )
    .bind(e.legal_entity_id)
    .bind(e.organization_id)
    .bind(year)
    .bind(number)
    .bind(issued_on)
    .bind(e.valid_until)
    .bind(json!(e.lines))
    .bind(e.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .bind(total(&e.lines))
    .bind(current.id).scalar_one()
    .await
    .map_err(|err| match crate::sql::db_error(&err) {
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => err.into(),
    })?;
    let saved = one(id).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// Modifica righe, validità e note di un preventivo aperto. Permesso `payment.record`.
#[utoipa::path(put, path = "/estimates/{id}", tag = "money", params(("id" = Uuid, Path)), request_body = EstimateInput,
    security(("session" = [])),
    responses((status = 200, body = Estimate), (status = 400, body = ErrorBody, description = "`invoice.invalid`: non è aperto"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(e): Json<EstimateInput>,
) -> Result<Json<Estimate>, AppError> {
    check(&e)?;
    current.require(PAYMENT_RECORD).await?;
    let done = crate::sql::query(
        "update estimate set organization_id = $2, valid_until = $3, lines = $4, notes = $5, total_cents = $6
         where id = $1 and status = 'open'",
    )
    .bind(id)
    .bind(e.organization_id)
    .bind(e.valid_until)
    .bind(json!(e.lines))
    .bind(e.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .bind(total(&e.lines)).exec()
    .await?;
    if done == 0 {
        one(id).await?;
        return Err(invalid("si modifica solo un preventivo aperto"));
    }
    let saved = one(id).await?;
    Ok(Json(saved))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct EstimateStatus {
    /// `open`, `accepted` o `rejected`.
    pub status: String,
}

/// Accetta, rifiuta o riapre un preventivo non ancora fatturato. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates/{id}/status", tag = "money", params(("id" = Uuid, Path)),
    request_body = EstimateStatus, security(("session" = [])),
    responses((status = 200, body = Estimate), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn set_status(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<EstimateStatus>,
) -> Result<Json<Estimate>, AppError> {
    if !["open", "accepted", "rejected"].contains(&s.status.as_str()) {
        return Err(invalid("stato: aperto, accettato o rifiutato"));
    }
    current.require(PAYMENT_RECORD).await?;
    let done =
        crate::sql::query("update estimate set status = $2 where id = $1 and status <> 'invoiced'")
            .bind(id)
            .bind(&s.status)
            .exec()
            .await?;
    if done == 0 {
        one(id).await?;
        return Err(invalid("il preventivo è già diventato una fattura"));
    }
    let saved = one(id).await?;
    Ok(Json(saved))
}

/// Trasforma il preventivo in fattura, con le stesse righe e la data di oggi; la fattura resta
/// collegata e il preventivo non cambia più. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates/{id}/invoice", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Invoice),
              (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`): rifiutato, già fatturato, o fattura non valida"),
              (status = 404, body = ErrorBody)))]
pub async fn to_invoice(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<Invoice>), AppError> {
    current.require(PAYMENT_RECORD).await?;
    // il lucchetto sul preventivo: due clic non fanno due fatture
    let (entity, organization, status, lines): (Uuid, Uuid, String, sqlx::types::Json<Vec<InvoiceLine>>) =
        crate::sql::query(
            "select legal_entity_id, organization_id, status, lines from estimate where id = $1 for update",
        )
        .bind(id).optional()
        .await?
        .ok_or(AppError::NotFound)?;
    match status.as_str() {
        "invoiced" => return Err(invalid("il preventivo è già diventato una fattura")),
        "rejected" => return Err(invalid("il preventivo è stato rifiutato")),
        _ => {}
    }
    let invoice = crate::invoices::create(InvoiceInput {
        legal_entity_id: entity,
        organization_id: organization,
        issued_on: None,
        lines: lines.0,
        tax_regime: None,
    })
    .await?;
    crate::sql::query("update estimate set status = 'invoiced', invoice_id = $2 where id = $1")
        .bind(id)
        .bind(invoice.id)
        .exec()
        .await?;
    crate::events::emit(
        "estimate.invoiced",
        "estimate",
        id,
        json!({"invoice_id": invoice.id}),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(invoice)))
}

/// Preventivi a un'organizzazione, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{id}/estimates", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Estimate>)))]
pub async fn of_organization(
    current: CurrentAccount,
    Path(organization): Path<Uuid>,
) -> Result<Json<Vec<Estimate>>, AppError> {
    current.require(PERSON_READ).await?;
    let rows = crate::sql::query_built(&format!(
        "{ESTIMATES} where x.organization_id = $1 order by x.issued_on desc, x.number desc"
    ))
    .bind(organization)
    .all()
    .await?;
    Ok(Json(rows))
}

const ESTIMATE_HTML: &str = include_str!("../templates/estimate.html");

/// Il preventivo in PDF, con la carta intestata dell'entità. Permesso `person.read`.
#[utoipa::path(get, path = "/estimates/{id}/pdf", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"),
              (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn pdf(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    current.require(PERSON_READ).await?;
    let e = one(id).await?;
    let mut data = crate::document_templates::context_for(
        &current.tenant,
        "estimate",
        None,
        Some(e.legal_entity_id),
        "",
    )
    .await?;
    let recipient: serde_json::Value = crate::sql::query(
        "select jsonb_build_object('name', name, 'tax_code', tax_code, 'vat_number', vat_number, 'address', address)
         from organization where id = $1",
    )
    .bind(e.organization_id).scalar_one()
    .await?;
    let lines: Vec<serde_json::Value> = e
        .lines
        .iter()
        .map(|l| {
            json!({"description": l.description, "quantity": l.quantity, "unit": l.unit_cents,
                   "amount": l.quantity * l.unit_cents, "vat": l.vat_nature.clone().unwrap_or_else(|| format!("{}%", l.vat_rate))})
        })
        .collect();
    let taxable: i64 = e.lines.iter().map(|l| l.quantity * l.unit_cents).sum();
    data["estimate"] = json!({"number": e.number, "date": e.issued_on.to_string(),
        "valid_until": e.valid_until.map(|d| d.to_string()), "notes": e.notes, "lines": lines,
        "taxable": taxable, "vat": e.total_cents - taxable, "total": e.total_cents});
    data["recipient"] = recipient;
    let (html, paper) = crate::layouts::on_letterhead(ESTIMATE_HTML, &data, None).await?;
    let bytes = crate::pdf::render(state.pdf_service.as_deref(), html, paper, false).await?;
    let mut res = bytes.into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    let name = format!(
        "inline; filename=\"preventivo-{}.pdf\"",
        e.number.replace('/', "-")
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&name).map_err(|err| AppError::Internal(err.to_string()))?,
    );
    Ok(res)
}
