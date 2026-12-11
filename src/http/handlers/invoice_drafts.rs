//! Fatture in bozza: si creano, si modificano e si eliminano senza consumare numeri; «Emetti»
//! assegna numero e data con gli stessi controlli della fattura e da lì il documento non cambia
//! più (le correzioni passano dalla nota di credito). La fattura emessa tiene l'id della bozza.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::invoices::{Invoice, InvoiceInput, InvoiceLine, check_lines, total};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InvoiceDraftInput {
    pub legal_entity_id: Uuid,
    /// Il destinatario, persona o organizzazione.
    #[serde(default)]
    pub party_id: Option<Uuid>,
    pub lines: Vec<InvoiceLine>,
    /// Regime fiscale di chi emette (predefinito `RF01`, ordinario).
    #[serde(default)]
    pub tax_regime: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InvoiceDraft {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub party_id: Uuid,
    pub party_name: Option<String>,
    #[sqlx(json)]
    pub lines: Vec<InvoiceLine>,
    pub tax_regime: Option<String>,
    pub total_cents: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub updated_at: DateTime<Utc>,
}

const DRAFTS: &str = "select x.id, x.legal_entity_id, coalesce(x.person_id, x.organization_id) as party_id,
            (select s.display_name from party s where s.id = coalesce(x.person_id, x.organization_id)) as party_name,
            x.lines, x.tax_regime, x.total_cents, x.updated_at
     from invoice_draft x";

fn invalid(why: &str) -> AppError {
    AppError::InvoiceInvalid(why.into())
}

fn check(d: &InvoiceDraftInput) -> Result<(), AppError> {
    check_lines(&d.lines)?;
    if d.tax_regime
        .as_deref()
        .is_some_and(|r| !(r.len() == 4 && r.starts_with("RF")))
    {
        return Err(invalid("regime fiscale"));
    }
    Ok(())
}

async fn party(d: &InvoiceDraftInput) -> Result<crate::actions::parties::Pair, AppError> {
    let party = crate::actions::parties::pair(d.party_id).await?;
    if party == crate::actions::parties::Pair::default() {
        return Err(invalid("manca il destinatario"));
    }
    Ok(party)
}

async fn one(id: Uuid) -> Result<InvoiceDraft, AppError> {
    // SQL: il destinatario dalla coppia (sottoquery), come nell'elenco
    crate::sql::query_built(&format!("{DRAFTS} where x.id = $1"))
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)
}

/// Una bozza che non c'è: 409 se nel frattempo è diventata una fattura, altrimenti 404.
async fn missing(id: Uuid) -> AppError {
    let issued = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(id))
        .exists()
        .await;
    match issued {
        Ok(true) => AppError::InvoiceIssued,
        Ok(false) => AppError::NotFound,
        Err(e) => e.into(),
    }
}

fn not_found_on_fk(err: laravel::Error) -> AppError {
    if laravel::db::is_foreign_key_violation(&err) {
        AppError::NotFound
    } else {
        err.into()
    }
}

/// Le fatture in bozza dell'ente, dalle ultime modificate. Permesso `person.read`.
#[utoipa::path(get, path = "/invoice-drafts", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<InvoiceDraft>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InvoiceDraft>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: l'elenco delle bozze
    let rows = crate::sql::query_built(&format!("{DRAFTS} order by x.updated_at desc"))
        .all()
        .await?;
    Ok(Json(rows))
}

/// Nuova fattura in bozza: senza numero né data. Permesso `payment.record`.
#[utoipa::path(post, path = "/invoice-drafts", tag = "money", request_body = InvoiceDraftInput, security(("session" = [])),
    responses((status = 201, body = InvoiceDraft), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(d): Valid<InvoiceDraftInput>,
) -> laravel::Result<Created<InvoiceDraft>> {
    check(&d)?;
    current.authorize(PaymentPolicy::record, ()).await?;
    let party = party(&d).await?;
    let id = create!(models::InvoiceDraft {
        legal_entity_id: d.legal_entity_id,
        organization_id: party.organization_id,
        person_id: party.person_id,
        lines: json!(d.lines),
        tax_regime: d.tax_regime.clone(),
        total_cents: total(&d.lines),
        created_by_account_id: current.id,
    })
    .await
    .map_err(not_found_on_fk)?
    .id;
    Ok(Created(one(id).await?))
}

/// Modifica una bozza. Permesso `payment.record`.
#[utoipa::path(put, path = "/invoice-drafts/{invoice_draft}", tag = "money", params(("invoice_draft" = Uuid, Path)),
    request_body = InvoiceDraftInput, security(("session" = [])),
    responses((status = 200, body = InvoiceDraft), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`invoice.issued`: già emessa")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<InvoiceDraftInput>,
) -> laravel::Result<Json<InvoiceDraft>> {
    check(&d)?;
    current.authorize(PaymentPolicy::record, ()).await?;
    let party = party(&d).await?;
    let draft = models::InvoiceDraft::query().filter(models::InvoiceDraft::id.eq(id));
    let done = update!(draft {
        legal_entity_id: d.legal_entity_id,
        organization_id: party.organization_id,
        person_id: party.person_id,
        lines: json!(d.lines),
        tax_regime: d.tax_regime.clone(),
        total_cents: total(&d.lines),
    })
    .await
    .map_err(not_found_on_fk)?;
    if done == 0 {
        return Err(missing(id).await.into());
    }
    Ok(Json(one(id).await?))
}

/// Elimina una bozza: non ha numero, quindi la numerazione non cambia. Permesso `payment.record`.
#[utoipa::path(delete, path = "/invoice-drafts/{invoice_draft}", tag = "money", params(("invoice_draft" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`invoice.issued`: già emessa")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let done = models::InvoiceDraft::query()
        .filter(models::InvoiceDraft::id.eq(id))
        .delete()
        .await?;
    if done == 0 {
        return Err(missing(id).await.into());
    }
    Ok(NoContent)
}

/// Emette la bozza con la data di oggi e il numero successivo, con i controlli e l'XML della
/// fattura; la bozza diventa la fattura (stesso id) e non si modifica più. Permesso `payment.record`.
#[utoipa::path(post, path = "/invoice-drafts/{invoice_draft}/issue", tag = "money", params(("invoice_draft" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Invoice), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`invoice.issued`: già emessa")))]
pub async fn issue(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Invoice>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    // il lucchetto sulla bozza: due clic non fanno due fatture
    let Some(draft) = models::InvoiceDraft::query()
        .filter(models::InvoiceDraft::id.eq(id))
        .lock_for_update()
        .first()
        .await?
    else {
        return Err(missing(id).await.into());
    };
    let lines: Vec<InvoiceLine> = serde_json::from_value(draft.lines.clone())
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let invoice = crate::actions::invoices::issue(
        Some(id),
        InvoiceInput {
            legal_entity_id: draft.legal_entity_id,
            party_id: draft.person_id.or(draft.organization_id),
            issued_on: None,
            lines,
            tax_regime: draft.tax_regime.clone(),
        },
    )
    .await?;
    draft.delete().await?;
    Ok(Created(invoice))
}

/// La bozza in PDF, con la scritta «Bozza» e senza numero. Permesso `person.read`.
#[utoipa::path(get, path = "/invoice-drafts/{invoice_draft}/pdf", tag = "money", params(("invoice_draft" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"),
              (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn pdf(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let draft = one(id).await?;
    let (issuer, recipient, _) =
        crate::actions::invoices::copies(draft.legal_entity_id, Some(draft.party_id)).await?;
    let data =
        json!({"issuer": issuer, "recipient": recipient, "lines": draft.lines, "invoice": {}});
    let bytes = crate::actions::invoices::render_pdf(&state, data).await?;
    let mut res = bytes.into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline; filename=\"bozza-fattura.pdf\""),
    );
    Ok(res)
}
