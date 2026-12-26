//! Gli avvisi d'assenza della famiglia per le lezioni future.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::portal::editable;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Avviso d'assenza per una lezione futura della persona; la regola del registro decide se dà
/// diritto al recupero.
#[utoipa::path(post, path = "/portal/people/{person}/absences", tag = "portal", params(("person" = Uuid, Path)),
    request_body = crate::actions::recoveries::AbsenceInput, security(("session" = [])),
    responses((status = 200, body = crate::actions::recoveries::AbsenceNoticed),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(a): Valid<crate::actions::recoveries::AbsenceInput>,
) -> laravel::Result<Json<crate::actions::recoveries::AbsenceNoticed>> {
    editable(current.person_id, id).await?;
    let noticed = crate::actions::recoveries::notify(current.id, id, &a).await?;
    Ok(Json(noticed))
}
