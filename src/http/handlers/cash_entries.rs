//! Movimenti a mano della prima nota.

use crate::http::Valid;
use laravel::http::Created;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use laravel::model::create;

use crate::actions::ledger::{classify, invalid};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, LedgerPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CashEntryInput {
    pub cash_account_id: Uuid,
    #[schema(value_type = NaiveDate)]
    pub entry_date: laravel::time::civil::Date,
    /// Positivo entrata, negativo uscita.
    pub amount_cents: i64,
    pub description: String,
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
}

/// Movimento a mano (interessi, spese bancarie, un'entrata senza ricevuta). Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cash-entries", tag = "ledger", request_body = CashEntryInput,
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(e): Valid<CashEntryInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    if e.amount_cents == 0 || e.description.trim().is_empty() {
        return Err(invalid("importo e descrizione").into());
    }
    current.authorize(LedgerPolicy::manage, ()).await?;
    let id = create!(models::CashEntry {
        cash_account_id: e.cash_account_id,
        entry_date: e.entry_date,
        amount_cents: e.amount_cents,
        description: e.description.trim(),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    classify("cash_entry", id, e.cost_center_id, &e.tag_ids).await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}
