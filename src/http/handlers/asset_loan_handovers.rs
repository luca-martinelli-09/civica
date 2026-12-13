//! Il passaggio diretto di una consegna a un'altra persona: chiude quella di prima e ne apre una nuova.

use crate::http::Valid;
use laravel::http::Created;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::inventory::{in_list, invalid};
use crate::actions::loans::{LoanInput, insert, set_status};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, AssetLoan, InventoryPolicy};
use crate::support::time::from_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoanHandover {
    /// Chi lo riceve adesso.
    pub person_id: Uuid,
    /// Tipo della nuova consegna; predefinito quello di prima.
    pub kind: Option<String>,
    pub enrollment_id: Option<Uuid>,
    #[schema(value_type = Option<NaiveDate>)]
    pub due_on: Option<laravel::time::civil::Date>,
    /// Condizione vista al passaggio: chiude la consegna di prima e apre la nuova.
    pub condition: Option<String>,
    pub deposit_cents: Option<i64>,
}

/// Passaggio diretto a un'altra persona (da un allievo all'altro): chiude la consegna di oggi con la
/// condizione vista e ne apre una nuova con gli stessi accessori, con i controlli di sempre. La
/// cauzione di prima resta di chi l'ha versata e si rende come gli altri incassi.
/// Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/handover", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = LoanHandover, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(h): Valid<LoanHandover>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let mut loan = AssetLoan::query()
        .filter(AssetLoan::id.eq(id) & AssetLoan::returned_on.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if loan.person_id == Some(h.person_id) {
        return Err(invalid("è già suo").into());
    }
    let to = models::Person::find(h.person_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(c) = &h.condition
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco").into());
    }
    let today = crate::tenancy::today().await?;
    let note = loan.note_with(&format!("Passato a {} {}", to.first_name, to.last_name));
    let accessories = loan.accessory_list();
    let (asset, stock, quantity, kind) = (
        loan.asset_id,
        loan.asset_stock_id,
        loan.quantity,
        loan.kind.clone(),
    );
    let condition_in = h.condition.clone().or(loan.condition_out.clone());
    update!(loan {
        returned_on: from_naive(today),
        condition_in,
        note,
    })
    .await?;
    if let Some(asset) = asset {
        set_status(asset, "available").await?;
    }
    let new = insert(
        &LoanInput {
            asset_id: asset,
            asset_stock_id: stock,
            quantity,
            person_id: Some(h.person_id),
            organization_id: None,
            kind: h.kind.unwrap_or(kind),
            enrollment_id: h.enrollment_id,
            starts_on: Some(from_naive(today)),
            due_on: h.due_on,
            condition_out: h.condition,
            accessories,
            deposit_cents: h.deposit_cents,
            note: Some("Passaggio diretto dalla consegna precedente".into()),
        },
        current.id,
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Created(Saved { id: new }))
}
