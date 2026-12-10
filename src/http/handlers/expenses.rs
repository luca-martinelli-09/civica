//! Spese pagate da un conto.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col};
use laravel::model::create;

use crate::actions::ledger::{classify, ensure_unreconciled, invalid, unclassify};
use crate::actions::media::Collection;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, LedgerPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ExpenseInput {
    pub cash_account_id: Uuid,
    /// Il fornitore in anagrafica, persona o organizzazione; in alternativa la vecchia `organization_id`.
    #[serde(default)]
    pub party_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Fornitore senza scheda.
    pub supplier: Option<String>,
    pub description: String,
    pub amount_cents: i64,
    #[schema(value_type = NaiveDate)]
    pub paid_on: laravel::time::civil::Date,
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
}

/// Una spesa pagata da un conto; il giustificativo si allega dopo. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/expenses", tag = "ledger", request_body = ExpenseInput,
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(e): Valid<ExpenseInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    if e.amount_cents <= 0 || e.description.trim().is_empty() {
        return Err(invalid("importo e descrizione").into());
    }
    current.authorize(LedgerPolicy::manage, ()).await?;
    let party = crate::actions::parties::pair(e.party_id, e.organization_id).await?;
    let id = create!(models::Expense {
        cash_account_id: e.cash_account_id,
        organization_id: party.organization_id,
        person_id: party.person_id,
        supplier: e
            .supplier
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty()),
        description: e.description.trim(),
        amount_cents: e.amount_cents,
        paid_on: e.paid_on,
        created_by_account_id: current.id,
    })
    .await?
    .id;
    classify("expense", id, e.cost_center_id, &e.tag_ids).await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}

/// Modifica una spesa, coi suoi tag e centro di costo; non se la banca la riconcilia. Permesso
/// `ledger.manage`.
#[utoipa::path(put, path = "/expenses/{expense}", tag = "ledger", params(("expense" = Uuid, Path)),
    request_body = ExpenseInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(e): Valid<ExpenseInput>,
) -> laravel::Result<NoContent> {
    if e.amount_cents <= 0 || e.description.trim().is_empty() {
        return Err(invalid("importo e descrizione").into());
    }
    current.authorize(LedgerPolicy::manage, ()).await?;
    ensure_unreconciled("expense_id", id).await?;
    let party = crate::actions::parties::pair(e.party_id, e.organization_id).await?;
    let done = db::table("expense")
        .filter(col("id").eq(id))
        .update(laravel::db::values! {
            cash_account_id: e.cash_account_id,
            organization_id: party.organization_id,
            person_id: party.person_id,
            supplier: e.supplier.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            description: e.description.trim(),
            amount_cents: e.amount_cents,
            paid_on: e.paid_on,
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    unclassify("expense", id).await?;
    classify("expense", id, e.cost_center_id, &e.tag_ids).await?;
    Ok(NoContent)
}

/// Toglie una spesa col suo giustificativo; non se la banca la riconcilia. Permesso
/// `ledger.manage`.
#[utoipa::path(delete, path = "/expenses/{expense}", tag = "ledger", params(("expense" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    ensure_unreconciled("expense_id", id).await?;
    unclassify("expense", id).await?;
    // il file sparisce con la pulizia notturna dei media senza riga
    db::table("media")
        .filter(
            col("model_type").eq(Collection::ExpenseAttachment.model_type())
                & col("model_id").eq(id),
        )
        .delete()
        .await?;
    if db::table("expense")
        .filter(col("id").eq(id))
        .delete()
        .await?
        == 0
    {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Expense {
    pub id: Uuid,
    pub has_attachment: bool,
}

/// Quali spese hanno il giustificativo. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/expenses", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<Expense>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Expense>>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let rows: Vec<(Uuid, bool)> = db::table("expense as e")
        .left_join(
            "media as x",
            col("x.tenant_id").eq(col("e.tenant_id"))
                & col("x.model_type").eq(Collection::ExpenseAttachment.model_type())
                & col("x.model_id").eq(col("e.id"))
                & col("x.collection").eq(Collection::ExpenseAttachment.name()),
        )
        .select(("e.id", db::raw!("x.id is not null").alias("has_attachment")))
        .order_by(col("e.paid_on").desc())
        .get()
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, has_attachment)| Expense { id, has_attachment })
            .collect(),
    ))
}
