//! La copia firmata del verbale di consegna, tornata in segreteria.

use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{AssetLoan, InventoryPolicy};

/// Segna che la copia firmata del verbale è tornata in segreteria. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/signature", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let done = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::signed_received_on.is_null())
        .update_values(
            values! { signed_received_on: db::raw!("(now() at time zone 'Europe/Rome')::date") },
        )
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
