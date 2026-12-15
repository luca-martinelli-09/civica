//! Il prossimo numero delle ricevute di un'entità giuridica, nella serie del suo prefisso.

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
pub struct ReceiptCounterInput {
    /// Il numero della prossima ricevuta dell'anno in corso.
    pub next: i32,
}

/// Fa ripartire le ricevute dell'anno, nella serie del prefisso salvato, dal numero dato: per
/// seguire una numerazione tenuta altrove. Solo in avanti. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/receipt-counter", tag = "structure",
    params(("legal_entity" = Uuid, Path)), request_body = ReceiptCounterInput, security(("session" = [])),
    responses((status = 204, description = "Impostato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`legal_entity.receipt_counter_backwards`: sotto l'ultimo numero emesso, o fuori da 1-999999")))]
pub async fn update(
    current: CurrentAccount,
    entity: models::LegalEntity,
    Valid(input): Valid<ReceiptCounterInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    if !(1..=999_999).contains(&input.next) {
        return Err(AppError::ReceiptCounterBackwards.into());
    }
    let year = crate::tenancy::today().await?.year() as i16;
    let series = entity.receipt_prefix;
    crate::actions::receipts::start_at(entity.id, &series, year, input.next).await?;
    events::emit(
        "legal_entity.receipt_counter_set",
        "legal_entity",
        entity.id,
        json!({"series": series, "year": year, "next": input.next}),
    )
    .await?;
    Ok(NoContent)
}
