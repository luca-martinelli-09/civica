//! Distinte SEPA dei bonifici (pain.001) di compensi e rimborsi spese.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, Compensation as Paid, LegalEntity, PayoutBatch as Batch, StaffPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PayoutInput {
    pub legal_entity_id: Uuid,
    #[schema(value_type = NaiveDate)]
    pub execution_date: laravel::time::civil::Date,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PayoutLine {
    pub person_name: String,
    pub amount_cents: i64,
    /// Perché resta fuori: `no_iban` o `not_verified`.
    pub reason: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Payout {
    pub id: Uuid,
    pub included: Vec<PayoutLine>,
    pub excluded: Vec<PayoutLine>,
    pub total_cents: i64,
}

/// Prepara la distinta dei bonifici: i compensi non pagati dell'entità, per chi ha un IBAN
/// valido e verificato dal tesoriere; gli altri restano fuori con il motivo. Permesso
/// `payout.manage`.
#[utoipa::path(post, path = "/payout-batches", tag = "staff", request_body = PayoutInput, security(("session" = [])),
    responses((status = 201, body = Payout), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(p): Valid<PayoutInput>,
) -> laravel::Result<Created<Payout>> {
    current.authorize(StaffPolicy::pay, ()).await?;
    let iban = LegalEntity::query()
        .filter(LegalEntity::id.eq(p.legal_entity_id))
        .value(LegalEntity::sepa_iban)
        .await?
        .ok_or(AppError::NotFound)?;
    if iban.is_none() {
        return Err(AppError::StaffInvalid("l'entità non ha l'IBAN da cui pagare".into()).into());
    }
    // le righe dei compensi da pagare si bloccano: una distinta alla volta
    let rows = crate::actions::data::payout_batches::lock_compensations(p.legal_entity_id).await?;
    let id = create!(Batch {
        legal_entity_id: p.legal_entity_id,
        execution_date: p.execution_date,
        created_by_account_id: current.id,
    })
    .await?
    .id;
    let (mut included, mut excluded) = (vec![], vec![]);
    for (compensation, name, amount, account, verified) in rows {
        match (account, verified) {
            (Some(account), true) => {
                update!(Paid::query().filter(Paid::id.eq(compensation)) {
                    payout_batch_id: id,
                    paid_to_account_id: account,
                })
                .await?;
                included.push(PayoutLine {
                    person_name: name,
                    amount_cents: amount,
                    reason: None,
                });
            }
            (account, _) => excluded.push(PayoutLine {
                person_name: name,
                amount_cents: amount,
                reason: Some(
                    if account.is_some() {
                        "not_verified"
                    } else {
                        "no_iban"
                    }
                    .into(),
                ),
            }),
        }
    }
    // i rimborsi spese approvati, con le stesse regole sull'IBAN
    let claims = crate::actions::data::payout_batches::lock_claims(p.legal_entity_id).await?;
    for (claim, name, amount, account, verified) in claims {
        match (account, verified) {
            (Some(account), true) => {
                update!(models::ExpenseClaim::query().filter(models::ExpenseClaim::id.eq(claim)) {
                    payout_batch_id: id,
                    paid_to_account_id: account,
                })
                .await?;
                included.push(PayoutLine {
                    person_name: name,
                    amount_cents: amount,
                    reason: None,
                });
            }
            (account, _) => excluded.push(PayoutLine {
                person_name: name,
                amount_cents: amount,
                reason: Some(
                    if account.is_some() {
                        "not_verified"
                    } else {
                        "no_iban"
                    }
                    .into(),
                ),
            }),
        }
    }
    if included.is_empty() {
        return Err(AppError::StaffInvalid(
            "nessun compenso da pagare con un IBAN verificato".into(),
        )
        .into());
    }
    let total_cents = included.iter().map(|l| l.amount_cents).sum();
    Ok(Created(Payout {
        id,
        included,
        excluded,
        total_cents,
    }))
}

pub use crate::actions::data::payout_batches::PayoutBatch;

/// Le distinte dei bonifici. Permesso `payout.manage`.
#[utoipa::path(get, path = "/payout-batches", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<PayoutBatch>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PayoutBatch>>> {
    current.authorize(StaffPolicy::pay, ()).await?;
    let rows = crate::actions::data::payout_batches::list().await?;
    Ok(Json(rows))
}
