//! Il prossimo numero delle fatture di un'entità giuridica, nella serie del suo prefisso.

use crate::http::Valid;
use chrono::Datelike as _;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;
use serde_json::json;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, LegalEntityPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InvoiceCounterInput {
    /// Il numero della prossima fattura dell'anno in corso.
    pub next: i32,
}

/// Fa ripartire le fatture dell'anno, nella serie del prefisso salvato, dal numero dato: per
/// seguire una numerazione tenuta altrove. Solo in avanti. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/invoice-counter", tag = "structure",
    params(("legal_entity" = Uuid, Path)), request_body = InvoiceCounterInput, security(("session" = [])),
    responses((status = 204, description = "Impostato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`legal_entity.invoice_counter_backwards`: sotto l'ultimo numero emesso, o fuori da 1-999999")))]
pub async fn update(
    current: CurrentAccount,
    entity: models::LegalEntity,
    Valid(input): Valid<InvoiceCounterInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let year = crate::tenancy::today().await?.year() as i16;
    let series = entity.invoice_prefix;
    if !crate::actions::receipts::start_at(entity.id, "invoice", &series, year, input.next).await? {
        return Err(AppError::InvoiceCounterBackwards.into());
    }
    events::emit(
        "legal_entity.invoice_counter_set",
        "legal_entity",
        entity.id,
        json!({"series": series, "year": year, "next": input.next}),
    )
    .await?;
    Ok(NoContent)
}
