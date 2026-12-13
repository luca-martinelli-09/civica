//! Soci diventati maggiorenni in una categoria da minorenne: la proposta di cambio categoria.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::data::coming_of_age::ComingOfAge;
use crate::auth::CurrentAccount;
use crate::http::handlers::membership_ratifications::EntityFilter;
use crate::models::MembershipPolicy;

/// Soci maggiorenni ancora in una categoria da minorenne: la proposta di cambio categoria
/// (con il voto e la quota dal periodo successivo, secondo le regole). Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/coming-of-age", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<ComingOfAge>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> laravel::Result<Json<Vec<ComingOfAge>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let rows = crate::actions::data::coming_of_age::list(q.legal_entity_id).await?;
    Ok(Json(rows))
}
