//! L'effetto di una correzione o di una rimozione di movimenti, prima di farla.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::movement_edits::{self, MovementImpact};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::movements::MovementRef;
use crate::models::LedgerPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ImpactInput {
    pub movements: Vec<MovementRef>,
}

/// Prima di correggere o togliere: per ogni movimento la riga della banca che si scollega, le
/// ricevute che non cambiano, gli addebiti che pagava. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/movements/impact", tag = "ledger", request_body = ImpactInput,
    security(("session" = [])),
    responses((status = 200, body = Vec<MovementImpact>), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Valid(i): Valid<ImpactInput>,
) -> laravel::Result<Json<Vec<MovementImpact>>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let mut out = Vec::with_capacity(i.movements.len());
    for m in &i.movements {
        out.push(movement_edits::impact(&m.source, m.source_id).await?);
    }
    Ok(Json(out))
}
