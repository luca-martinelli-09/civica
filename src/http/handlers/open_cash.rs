//! La cassa aperta dell'operatore: i contanti incassati per un'entità e non ancora chiusi.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::cash_closings::{self, OpenCash};
use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntityQuery {
    pub legal_entity_id: Uuid,
}

/// Contanti incassati dall'operatore per l'entità e non ancora chiusi. Permesso `payment.record`.
#[utoipa::path(get, path = "/cash/open", tag = "money", params(EntityQuery), security(("session" = [])),
    responses((status = 200, body = OpenCash)))]
pub async fn show(
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> laravel::Result<Json<OpenCash>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Json(
        cash_closings::open(current.id, q.legal_entity_id).await?,
    ))
}
