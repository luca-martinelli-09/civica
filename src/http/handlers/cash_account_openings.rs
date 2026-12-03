//! Saldo d'apertura di un conto.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::db::{self, values};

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
    db::table("cash_account_opening")
        .upsert(
            values! {
                cash_account_id: id,
                opening_on: o.opening_on,
                opening_cents: o.opening_cents,
                set_by_account_id: current.id,
            },
            ["tenant_id", "cash_account_id", "opening_on"],
            ["opening_cents", "set_by_account_id"],
        )
        .await?;
    Ok(NoContent)
}
