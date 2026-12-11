//! Preventivi a un'organizzazione o a una persona: le stesse righe e IVA delle fatture, numerati per entità e anno
//! (`P2026/0001`; non sono documenti fiscali, quindi senza i vincoli della numerazione fiscale),
//! con validità e note. Restano modificabili finché sono aperti; si accettano o si rifiutano, e
//! «Trasforma in fattura» emette la fattura con le stesse righe per la stessa via della fattura
//! (stessi controlli, XML FatturaPA), collegandola al preventivo. Il PDF si compone con la carta
//! intestata dell'entità.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::AppState;
use crate::actions::invoices::{Invoice, InvoiceInput, InvoiceLine, check_lines, total};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::{from_naive, to_naive};

fn invalid(why: &str) -> AppError {
    AppError::InvoiceInvalid(why.into())
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EstimateInput {
    pub legal_entity_id: Uuid,
    /// Il destinatario, persona o organizzazione.
    #[serde(default)]
    pub party_id: Option<Uuid>,
    /// Predefinita oggi.
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub issued_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_until: Option<laravel::time::civil::Date>,
    pub lines: Vec<InvoiceLine>,
    pub notes: Option<String>,
}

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

pub(crate) const ESTIMATES: &str = "select x.id, x.legal_entity_id, x.party_id,
            (select s.display_name from party s where s.id = x.party_id) as party_name, x.organization_id,
            'P' || x.year || '/' || lpad(x.number::text, greatest(4, length(x.number::text)), '0') as number, x.issued_on, x.valid_until,
            x.lines, x.notes, x.total_cents, x.status, x.invoice_id,
            (select d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0') from fiscal_document d where d.id = x.invoice_id) as invoice_number,
            m.sent_at at time zone 'UTC' as emailed_at, m.recipient as emailed_to
     from estimate x
     left join lateral (select e.sent_at, e.recipient from document_email e where e.estimate_id = x.id
                        order by e.sent_at desc limit 1) m on true";

fn notes(e: &EstimateInput) -> Option<String> {
    e.notes
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
}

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

/// Il destinatario: c'è sempre, persona o organizzazione.
async fn party(e: &EstimateInput) -> Result<crate::actions::parties::Pair, AppError> {
    let party = crate::actions::parties::pair(e.party_id).await?;
    if party == crate::actions::parties::Pair::default() {
        return Err(invalid("manca il destinatario"));
    }
    Ok(party)
}

async fn one(id: Uuid) -> Result<Estimate, AppError> {
    // SQL: numero mostrato e numero della fattura collegata (sottoquery), come nell'elenco
    crate::sql::query_built(&format!("{ESTIMATES} where x.id = $1"))
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)
}

/// Tutti i preventivi dell'ente, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/estimates", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<Estimate>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Estimate>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: l'elenco dei preventivi
    let rows = crate::sql::query_built(&format!(
        "{ESTIMATES} order by x.issued_on desc, x.number desc"
    ))
    .all()
    .await?;
    Ok(Json(rows))
}

/// Nuovo preventivo. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates", tag = "money", request_body = EstimateInput, security(("session" = [])),
    responses((status = 201, body = Estimate), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(e): Valid<EstimateInput>,
) -> laravel::Result<Created<Estimate>> {
    check(&e)?;
    current.authorize(PaymentPolicy::record, ()).await?;
    let party = party(&e).await?;
    let issued_on = match e.issued_on.map(to_naive) {
        Some(d) => d,
        None => crate::tenancy::today().await?,
    };
    let year = issued_on.year() as i16;
    // SQL: il numero successivo della serie da `next_document_number`, un upsert atomico
    let number: i32 = crate::sql::query("select next_document_number($1, 'estimate', '', $2)")
        .bind(e.legal_entity_id)
        .bind(year)
        .scalar_one()
        .await
        .map_err(|err| match crate::sql::db_error(&err) {
            Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => err.into(),
        })?;
    let id = create!(models::Estimate {
        legal_entity_id: e.legal_entity_id,
        organization_id: party.organization_id,
        person_id: party.person_id,
        year,
        number,
        issued_on: from_naive(issued_on),
        valid_until: e.valid_until,
        lines: json!(e.lines),
        notes: notes(&e),
        total_cents: total(&e.lines),
        created_by_account_id: current.id,
    })
    .await
    .map_err(|err| {
        if laravel::db::is_foreign_key_violation(&err) {
            AppError::NotFound
        } else {
            err.into()
        }
    })?
    .id;
    let saved = one(id).await?;
    Ok(Created(saved))
}

/// Modifica righe, validità e note di un preventivo aperto. Permesso `payment.record`.
#[utoipa::path(put, path = "/estimates/{estimate}", tag = "money", params(("estimate" = Uuid, Path)), request_body = EstimateInput,
    security(("session" = [])),
    responses((status = 200, body = Estimate), (status = 400, body = ErrorBody, description = "`invoice.invalid`: non è aperto"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(e): Valid<EstimateInput>,
) -> laravel::Result<Json<Estimate>> {
    check(&e)?;
    current.authorize(PaymentPolicy::record, ()).await?;
    let party = party(&e).await?;
    let open = models::Estimate::query()
        .filter(models::Estimate::id.eq(id))
        .filter(models::Estimate::status.eq("open"));
    let done = update!(open {
        organization_id: party.organization_id,
        person_id: party.person_id,
        valid_until: e.valid_until,
        lines: json!(e.lines),
        notes: notes(&e),
        total_cents: total(&e.lines),
    })
    .await?;
    if done == 0 {
        one(id).await?;
        return Err(invalid("si modifica solo un preventivo aperto").into());
    }
    let saved = one(id).await?;
    Ok(Json(saved))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EstimateStatus {
    /// `open`, `accepted` o `rejected`.
    pub status: String,
}

/// Accetta, rifiuta o riapre un preventivo non ancora fatturato. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates/{estimate}/status", tag = "money", params(("estimate" = Uuid, Path)),
    request_body = EstimateStatus, security(("session" = [])),
    responses((status = 200, body = Estimate), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn change_status(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(s): Valid<EstimateStatus>,
) -> laravel::Result<Json<Estimate>> {
    if !["open", "accepted", "rejected"].contains(&s.status.as_str()) {
        return Err(invalid("stato: aperto, accettato o rifiutato").into());
    }
    current.authorize(PaymentPolicy::record, ()).await?;
    let not_invoiced = models::Estimate::query()
        .filter(models::Estimate::id.eq(id))
        .filter(models::Estimate::status.ne("invoiced"));
    let done = update!(not_invoiced { status: &s.status }).await?;
    if done == 0 {
        one(id).await?;
        return Err(invalid("il preventivo è già diventato una fattura").into());
    }
    let saved = one(id).await?;
    Ok(Json(saved))
}

/// Trasforma il preventivo in fattura, con le stesse righe e la data di oggi; la fattura resta
/// collegata e il preventivo non cambia più. Permesso `payment.record`.
#[utoipa::path(post, path = "/estimates/{estimate}/invoice", tag = "money", params(("estimate" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Invoice),
              (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`): rifiutato, già fatturato, o fattura non valida"),
              (status = 404, body = ErrorBody)))]
pub async fn invoice(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Invoice>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    // il lucchetto sul preventivo: due clic non fanno due fatture
    let estimate = models::Estimate::query()
        .filter(models::Estimate::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, organization, person, status) = (
        estimate.legal_entity_id,
        estimate.organization_id,
        estimate.person_id,
        estimate.status,
    );
    let lines: Vec<InvoiceLine> = serde_json::from_value(estimate.lines)
        .map_err(|err| AppError::Internal(err.to_string()))?;
    match status.as_str() {
        "invoiced" => return Err(invalid("il preventivo è già diventato una fattura").into()),
        "rejected" => return Err(invalid("il preventivo è stato rifiutato").into()),
        _ => {}
    }
    let invoice = crate::actions::invoices::create(InvoiceInput {
        legal_entity_id: entity,
        party_id: person.or(organization),
        issued_on: None,
        lines,
        tax_regime: None,
    })
    .await?;
    update!(models::Estimate::query().filter(models::Estimate::id.eq(id)) {
        status: "invoiced",
        invoice_id: invoice.id,
    })
    .await?;
    crate::events::emit(
        "estimate.invoiced",
        "estimate",
        id,
        json!({"invoice_id": invoice.id}),
    )
    .await?;
    Ok(Created(invoice))
}

const ESTIMATE_HTML: &str = include_str!("../../../templates/estimate.html");

/// Il preventivo in PDF, con la carta intestata dell'entità. Permesso `person.read`.
#[utoipa::path(get, path = "/estimates/{estimate}/pdf", tag = "money", params(("estimate" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"),
              (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn pdf(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let (bytes, name) = file(&state, &current.tenant, id).await?;
    let mut res = bytes.into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("inline; filename=\"{name}\""))
            .map_err(|err| AppError::Internal(err.to_string()))?,
    );
    Ok(res)
}

/// Il PDF del preventivo sulla carta intestata dell'entità, col nome del file.
pub(crate) async fn file(
    state: &AppState,
    tenant: &crate::tenancy::Tenant,
    id: Uuid,
) -> Result<(Vec<u8>, String), AppError> {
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
    Ok((
        bytes,
        format!("preventivo-{}.pdf", e.number.replace('/', "-")),
    ))
}
