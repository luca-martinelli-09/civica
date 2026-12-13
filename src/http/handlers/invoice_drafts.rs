//! Fatture in bozza: si creano, si modificano e si eliminano senza consumare numeri; «Emetti»
//! assegna numero e data con gli stessi controlli della fattura e da lì il documento non cambia
//! più (le correzioni passano dalla nota di credito). La fattura emessa tiene l'id della bozza.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::invoices::{InvoiceLine, check_lines, total};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

pub use crate::actions::data::invoice_drafts::InvoiceDraft;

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

/// Una bozza che non c'è: 409 se nel frattempo è diventata una fattura, altrimenti 404.
pub(crate) async fn missing(id: Uuid) -> AppError {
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
    let rows = crate::actions::data::invoice_drafts::list().await?;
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
    Ok(Created(
        crate::actions::data::invoice_drafts::find(id).await?,
    ))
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
    Ok(Json(crate::actions::data::invoice_drafts::find(id).await?))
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
