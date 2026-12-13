//! Consegne dei beni (analisi M16): un bene singolo o pezzi di un articolo a quantità a una
//! persona o a un'organizzazione, col tipo dall'elenco `loan_kinds`, le date, la condizione e gli
//! accessori; la cauzione è un addebito con natura "deposito cauzionale" (non un'entrata); il
//! verbale si compone dal modello `verbale-consegna`. Gli avvisi elencano le consegne scadute e
//! quelle di chi ha lasciato il corso o non è più socio. Permesso `loan.manage`.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::data::asset_loans::Loan;
use crate::actions::loans::{LoanInput, insert};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::structure::Saved;
use crate::models::InventoryPolicy;

/// Consegna un bene. Un bene singolo è consegnato a una persona alla volta e solo se è
/// disponibile; un articolo a quantità solo entro i pezzi disponibili. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans", tag = "inventory", request_body = LoanInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`asset.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`asset.on_loan`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(l): Valid<LoanInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(InventoryPolicy::lend, ()).await?;
    let id = insert(&l, current.id, &current.tenant.default_locale).await?;
    Ok(Created(Saved { id }))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LoanQuery {
    /// Solo quelle ancora fuori.
    #[serde(default)]
    pub open: bool,
    /// Solo quelle con un avviso.
    #[serde(default)]
    pub alerts: bool,
    #[param(nullable)]
    pub person_id: Option<Uuid>,
}

/// Le consegne, con gli avvisi. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans", tag = "inventory", params(LoanQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<LoanQuery>,
) -> laravel::Result<Json<Vec<Loan>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = crate::actions::data::asset_loans::list(
        &current.tenant.default_locale,
        q.open,
        q.alerts,
        q.person_id,
    )
    .await?;
    Ok(Json(rows))
}
