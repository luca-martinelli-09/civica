//! I movimenti di una voce del rendiconto per cassa, e quelli ancora senza voce.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::statements::{StatementMovement, entity, line_movements};
use crate::auth::CurrentAccount;
use crate::http::Query;
use crate::models::LedgerPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LineQuery {
    /// Il codice della voce (`in.A4`); senza, i movimenti da classificare.
    #[param(nullable)]
    pub line: Option<String>,
}

/// I movimenti dell'esercizio in una voce del rendiconto; senza voce, quelli da classificare.
/// Permesso `ledger.manage`.
#[utoipa::path(get, path = "/legal-entities/{legal_entity}/cash-statements/{year}/movements", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("year" = i16, Path), LineQuery), security(("session" = [])),
    responses((status = 200, body = Vec<StatementMovement>)))]
pub async fn index(
    current: CurrentAccount,
    Params((legal_entity, year)): Params<(Uuid, i16)>,
    Query(q): Query<LineQuery>,
) -> laravel::Result<Json<Vec<StatementMovement>>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let entity = entity(legal_entity).await?;
    let line = q.line.as_deref().filter(|l| !l.is_empty());
    Ok(Json(
        line_movements(&current.tenant.default_locale, &entity, year, line).await?,
    ))
}
