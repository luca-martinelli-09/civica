//! La verifica dell'IBAN di un collaboratore da parte del tesoriere (che non è chi l'ha inserito).

use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::model::update;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{PayeeBankAccount, StaffPolicy};

/// Il tesoriere verifica l'IBAN (con chi l'ha comunicato, fuori dal gestionale): da qui vale per
/// i bonifici. Chi l'ha inserito non lo verifica. Permesso `payout.manage`.
#[utoipa::path(post, path = "/payee-accounts/{payee_account}/verification", tag = "staff", params(("payee_account" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`staff.invalid`: chi verifica non è chi ha inserito"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(StaffPolicy::pay, ()).await?;
    let done = update!(PayeeBankAccount::query()
        .filter(PayeeBankAccount::id.eq(id) & PayeeBankAccount::valid_to.is_null())
        .filter(PayeeBankAccount::verified_at.is_null()) {
        verified_by_account_id: current.id,
        verified_at: laravel::now(),
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => {
            AppError::StaffInvalid("chi verifica l'IBAN non è chi l'ha inserito".into())
        }
        _ => e.into(),
    })?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
