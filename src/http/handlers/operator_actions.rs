//! Il registro delle azioni degli operatori della console (`platform.operator_action`): chi ha
//! fatto cosa, su quale ente o operatore, da quale IP. Lo scrive `actions::console::record`.

use crate::http::Query;
use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::Operator;
use crate::error::ErrorBody;
use crate::pagination::{FilterChoice, PageQuery};
use crate::support::time::to_naive;

pub use crate::actions::data::operator_actions::OperatorAction;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OperatorActionQuery {
    /// L'operatore che ha agito.
    #[param(nullable)]
    pub operator: Option<Uuid>,
    /// Il tipo di azione, o la sua famiglia (`tenant` per tutte le `tenant.*`).
    #[param(nullable)]
    pub action: Option<String>,
    /// `tenant`, `operator`, `access_recovery`, `session`.
    #[param(nullable)]
    pub target_type: Option<String>,
    #[param(nullable)]
    pub target_id: Option<Uuid>,
    /// Dal giorno (italiano).
    #[param(nullable, value_type = Option<chrono::NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Fino al giorno (italiano).
    #[param(nullable, value_type = Option<chrono::NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OperatorActionPage {
    pub items: Vec<OperatorAction>,
    /// Righe in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Gli operatori, per il filtro (anche gli eliminati, che restano nello storico).
    pub operators: Vec<FilterChoice>,
    /// Le azioni presenti nel registro, per il filtro.
    pub actions: Vec<String>,
}

/// Le azioni degli operatori, dalle più recenti, a pagine e coi filtri.
#[utoipa::path(get, path = "/platform/operator-actions", tag = "platform",
    params(OperatorActionQuery, PageQuery),
    responses((status = 200, body = OperatorActionPage), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    _operator: Operator,
    Query(q): Query<OperatorActionQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<OperatorActionPage>> {
    let action = q.action.as_deref().filter(|a| !a.is_empty());
    let (rows, total) = crate::actions::data::operator_actions::page(
        &page,
        q.operator,
        action,
        q.target_type.as_deref().filter(|s| !s.is_empty()),
        q.target_id,
        q.from.map(to_naive),
        q.to.map(to_naive),
    )
    .await?;
    let operators = crate::actions::data::operator_actions::operators().await?;
    let actions = crate::actions::data::operator_actions::actions().await?;
    Ok(Json(OperatorActionPage {
        items: rows,
        total,
        page: page.page(),
        per_page: page.per_page(),
        operators,
        actions,
    }))
}
