//! I recuperi ancora da fare di una persona della famiglia.

use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// I recuperi ancora da fare della persona, separati per origine e con la scadenza.
#[utoipa::path(get, path = "/portal/people/{person}/recoveries", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<crate::actions::recoveries::OpenRecovery>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Vec<crate::actions::recoveries::OpenRecovery>>> {
    visible(current.person_id, id).await?;
    let open = crate::actions::recoveries::open_of(&current.tenant.default_locale, id).await?;
    Ok(Json(open))
}
