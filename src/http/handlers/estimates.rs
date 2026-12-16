//! Preventivi a un'organizzazione o a una persona: le stesse righe e IVA delle fatture, numerati per entità e anno
//! (`P2026/0001`; non sono documenti fiscali, quindi senza i vincoli della numerazione fiscale),
//! con validità e note. Restano modificabili finché sono aperti; si accettano o si rifiutano, e
//! «Trasforma in fattura» emette la fattura con le stesse righe per la stessa via della fattura
//! (stessi controlli, XML FatturaPA), collegandola al preventivo. Il PDF si compone con la carta
//! intestata dell'entità.

use crate::actions::removals;
use crate::http::Valid;
use chrono::Datelike;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::actions::estimates::{Estimate, one};
use crate::actions::invoices::{InvoiceLine, check_lines, total};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::{from_naive, to_naive};

pub(crate) fn invalid(why: &str) -> AppError {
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

/// Tutti i preventivi dell'ente, dai più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/estimates", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<Estimate>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Estimate>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = crate::actions::data::estimates::list().await?;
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
    let number = crate::actions::data::estimates::next_number(e.legal_entity_id, year).await?;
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

/// Elimina un preventivo ancora aperto e mai spedito; il suo numero non si riusa. Permesso
/// `payment.record`.
#[utoipa::path(delete, path = "/estimates/{estimate}", tag = "money", params(("estimate" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`estimate.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    estimate: models::Estimate,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::record, ()).await?;
    removals::refuse_if(estimate.status != "open", "estimate.in_use")?;
    removals::remove("estimate", estimate.id, "estimate.in_use").await?;
    Ok(NoContent)
}
