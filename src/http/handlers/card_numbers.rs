//! Il numero di una tessera di affiliazione, assegnato o corretto (di solito arriva dal portale).

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, CardPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CardNumber {
    pub card_number: Option<String>,
}

/// Assegna o corregge il numero di una tessera (di solito arriva dal portale dopo il caricamento).
/// Permesso `person.write`.
#[utoipa::path(put, path = "/cards/{card}/number", tag = "persons", params(("card" = Uuid, Path)),
    request_body = CardNumber, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut card: models::Card,
    Valid(n): Valid<CardNumber>,
) -> laravel::Result<NoContent> {
    current.authorize(CardPolicy::write, ()).await?;
    let card_number = n
        .card_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    update!(card { card_number }).await?;
    Ok(NoContent)
}
