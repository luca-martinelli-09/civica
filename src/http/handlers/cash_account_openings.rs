//! Saldo d'apertura di un conto.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::LedgerPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OpeningInput {
    #[schema(value_type = NaiveDate)]
    pub opening_on: laravel::time::civil::Date,
    pub opening_cents: i64,
}

/// Il saldo d'apertura di un conto a un giorno (di solito il primo dell'esercizio).
/// Permesso `ledger.manage`.
#[utoipa::path(put, path = "/cash-accounts/{cash_account}/opening", tag = "ledger", params(("cash_account" = Uuid, Path)),
    request_body = OpeningInput, security(("session" = [])), responses((status = 204)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(o): Valid<OpeningInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    crate::actions::data::cash_account_openings::upsert(
        id,
        o.opening_on,
        o.opening_cents,
        current.id,
    )
    .await?;
    Ok(NoContent)
}
