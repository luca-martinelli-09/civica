//! Le voci del rendiconto per cassa degli ETS (modello D), per scegliere quella di un tag.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::statement_lines::{LINES, ReportLine};
use crate::auth::CurrentAccount;
use crate::models::LedgerPolicy;

/// Le voci del modello D, nell'ordine del modello. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/report-lines", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<ReportLine>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<&'static [ReportLine]>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    Ok(Json(LINES))
}
