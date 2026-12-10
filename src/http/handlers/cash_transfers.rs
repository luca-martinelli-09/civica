//! Giroconti fra due conti.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::{Created, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::model::create;

use crate::actions::ledger::{ensure_unreconciled, invalid, unclassify};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, LedgerPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CashTransferInput {
    pub from_cash_account_id: Uuid,
    pub to_cash_account_id: Uuid,
    pub amount_cents: i64,
    #[schema(value_type = NaiveDate)]
    pub transferred_on: laravel::time::civil::Date,
    pub note: Option<String>,
}

/// Giroconto fra due conti (il versamento dei contanti in banca). Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cash-transfers", tag = "ledger", request_body = CashTransferInput,
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<CashTransferInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    if t.amount_cents <= 0 || t.from_cash_account_id == t.to_cash_account_id {
        return Err(invalid("importo e conti").into());
    }
    current.authorize(LedgerPolicy::manage, ()).await?;
    let id = create!(models::CashTransfer {
        from_cash_account_id: t.from_cash_account_id,
        to_cash_account_id: t.to_cash_account_id,
        amount_cents: t.amount_cents,
        transferred_on: t.transferred_on,
        note: t.note.filter(|n| !n.trim().is_empty()),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}

/// Toglie un giroconto; non se la banca lo riconcilia. Si corregge togliendolo e rifacendolo.
/// Permesso `ledger.manage`.
#[utoipa::path(delete, path = "/cash-transfers/{cash_transfer}", tag = "ledger", params(("cash_transfer" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    ensure_unreconciled("cash_transfer_id", id).await?;
    unclassify("cash_transfer", id).await?;
    if db::table("cash_transfer")
        .filter(col("id").eq(id))
        .delete()
        .await?
        == 0
    {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
