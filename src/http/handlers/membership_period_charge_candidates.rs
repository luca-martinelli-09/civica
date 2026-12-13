//! Gli addebiti del socio che si possono collegare a un periodo coperto.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::data::membership_period_charges::ChargeCandidate;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::MembershipPolicy;

/// Gli addebiti del socio che si possono collegare al periodo: non annullati e non già di un altro
/// periodo; prima le quote associative dell'anno del periodo, poi i più recenti. Permesso `membership.admit`.
#[utoipa::path(get, path = "/memberships/{membership}/periods/{period}/charge-candidates", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Vec<ChargeCandidate>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Json<Vec<ChargeCandidate>>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let rows = crate::actions::data::membership_period_charges::candidates(id, period).await?;
    Ok(Json(rows))
}
