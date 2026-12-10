//! Movimenti a mano della prima nota.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::{Created, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::model::create;

use crate::actions::ledger::{classify, ensure_unreconciled, invalid, unclassify};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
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

/// Modifica un movimento a mano; non se la banca lo riconcilia. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/cash-entries/{cash_entry}", tag = "ledger", params(("cash_entry" = Uuid, Path)),
    request_body = CashEntryInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(e): Valid<CashEntryInput>,
) -> laravel::Result<NoContent> {
    if e.amount_cents == 0 || e.description.trim().is_empty() {
        return Err(invalid("importo e descrizione").into());
    }
    current.authorize(LedgerPolicy::manage, ()).await?;
    ensure_unreconciled("cash_entry_id", id).await?;
    let done = db::table("cash_entry")
        .filter(col("id").eq(id))
        .update(laravel::db::values! {
            cash_account_id: e.cash_account_id,
            entry_date: e.entry_date,
            amount_cents: e.amount_cents,
            description: e.description.trim(),
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    unclassify("cash_entry", id).await?;
    classify("cash_entry", id, e.cost_center_id, &e.tag_ids).await?;
    Ok(NoContent)
}

/// Toglie un movimento a mano; non se la banca lo riconcilia. Permesso `ledger.manage`.
#[utoipa::path(delete, path = "/cash-entries/{cash_entry}", tag = "ledger", params(("cash_entry" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    ensure_unreconciled("cash_entry_id", id).await?;
    unclassify("cash_entry", id).await?;
    if db::table("cash_entry")
        .filter(col("id").eq(id))
        .delete()
        .await?
        == 0
    {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
