//! I danni di una consegna: l'addebito a chi ha avuto il bene, con la nota sulla consegna.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::structure::Saved;
use crate::models::{self, AssetLoan, InventoryPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoanDamage {
    /// Cosa è danneggiato o mancante.
    pub description: String,
    pub amount_cents: i64,
}

/// Addebito dei danni (o di un accessorio perso) a chi ha avuto il bene: un addebito con natura
/// «rimborso spese» nella sezione del bene, dovuto subito, e la nota sulla consegna.
/// [S] natura da far rivedere a un commercialista. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{asset_loan}/damage", tag = "inventory", params(("asset_loan" = Uuid, Path)),
    request_body = LoanDamage, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<LoanDamage>,
) -> laravel::Result<Created<Saved>> {
    let what = d.description.trim();
    if what.is_empty() || what.chars().count() > 200 || d.amount_cents <= 0 {
        return Err(invalid("descrizione e importo dei danni").into());
    }
    current.authorize(InventoryPolicy::lend, ()).await?;
    let (person, section, item) = crate::actions::data::asset_loans::damage_target(id).await?;
    let person = person.ok_or_else(|| invalid("i danni si addebitano a una persona"))?;
    let today = crate::tenancy::today().await?;
    let entity = models::Section::find_or_fail(section)
        .await?
        .legal_entity_id;
    let charge = crate::booking_shares::charge(
        "loan",
        entity,
        section,
        person,
        &format!("Danni · {item}: {what}"),
        today,
        d.amount_cents,
        "reimbursement",
        Some(current.id),
    )
    .await?;
    let line = format!("Addebitati i danni il {}: {what}", today.format("%d/%m/%Y"));
    AssetLoan::query()
        .filter(AssetLoan::id.eq(id))
        .update_values(values! { note: db::raw!("coalesce(note || E'\\n', '') || {line}") })
        .await?;
    Ok(Created(Saved { id: charge }))
}
