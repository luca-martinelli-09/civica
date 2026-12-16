//! Rimborsi spese chiesti per una persona.

use crate::http::Valid;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, StaffPolicy};
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ClaimInput {
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub description: String,
    pub amount_cents: i64,
    #[schema(value_type = NaiveDate)]
    pub incurred_on: laravel::time::civil::Date,
}

/// Tipo, descrizione, importo positivo e spesa non futura (`staff.invalid`).
pub(crate) fn check(c: &ClaimInput) -> Result<(), AppError> {
    if !["documented", "self_certified"].contains(&c.kind.as_str())
        || c.description.trim().is_empty()
        || c.amount_cents <= 0
        || to_naive(c.incurred_on) > crate::tenancy::today_offline()
    {
        return Err(AppError::StaffInvalid(
            "tipo, descrizione, importo e data della spesa".into(),
        ));
    }
    Ok(())
}

/// Chiede un rimborso spese. Lo staff o la persona stessa.
#[utoipa::path(post, path = "/persons/{person}/expense-claims", tag = "staff", params(("person" = Uuid, Path)),
    request_body = ClaimInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(c): Valid<ClaimInput>,
) -> laravel::Result<Created<Saved>> {
    check(&c)?;
    current.authorize(StaffPolicy::edit_person, &person).await?;
    let id = create!(models::ExpenseClaim {
        legal_entity_id: c.legal_entity_id,
        person_id: person,
        kind: &c.kind,
        description: c.description.trim(),
        amount_cents: c.amount_cents,
        incurred_on: c.incurred_on,
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok(Created(Saved { id }))
}
