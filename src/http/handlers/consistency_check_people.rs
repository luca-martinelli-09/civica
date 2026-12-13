//! Le persone segnalate oggi da un controllo di coerenza.

use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::conditions;
use crate::actions::data::consistency_check_people::FlaggedPerson;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PERSON_READ;

/// Persone segnalate oggi da un controllo. Permesso `person.read`.
#[utoipa::path(get, path = "/consistency-checks/{consistency_check}/people", tag = "structure", params(("consistency_check" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<FlaggedPerson>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Vec<FlaggedPerson>>> {
    current.require(PERSON_READ).await?;
    let (condition, params) = crate::actions::data::consistency_check_people::check(id)
        .await?
        .ok_or(AppError::NotFound)?;
    let bound = conditions::bind_params(&condition, &params).map_err(|_| AppError::CheckInvalid)?;
    let persons = crate::actions::data::consistency_check_people::living().await?;
    let today = crate::tenancy::today().await?;
    let mut flagged = Vec::new();
    // shortcut: i fatti si leggono una persona alla volta; con migliaia di persone servirà
    // leggerli in blocco (o tradurre la condizione in SQL)
    for p in persons {
        let facts = conditions::person_facts(p.id, today).await?;
        if conditions::evaluate(&bound, &facts) {
            flagged.push(p);
        }
    }
    Ok(Json(flagged))
}
