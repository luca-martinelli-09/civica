//! Gli avvisi della governance: amministratori, mandati in scadenza, persone da invitare.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::governance::Office;
use crate::auth::CurrentAccount;
use crate::models::GovernancePolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct GovernanceWarnings {
    /// Account che amministrano tutto l'ente.
    pub admins: i64,
    /// Un solo amministratore: se se ne va, nessuno può più assegnare i ruoli.
    pub single_admin: bool,
    /// Cariche col mandato che scade entro 60 giorni.
    pub terms_ending: Vec<Office>,
    /// Cariche in corso che concedono ruoli a una persona che non ha ancora un account.
    pub people_to_invite: Vec<OfficeToInvite>,
}

pub use crate::actions::data::governance_warnings::OfficeToInvite;

/// Gli avvisi della governance. Permesso `person.read`.
#[utoipa::path(get, path = "/governance/warnings", tag = "governance", security(("session" = [])),
    responses((status = 200, body = GovernanceWarnings)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<GovernanceWarnings>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    let admins = crate::actions::data::governance_warnings::admins().await?;
    let terms_ending =
        crate::actions::data::governance_warnings::terms_ending(&current.tenant.default_locale)
            .await?;
    let people_to_invite =
        crate::actions::data::governance_warnings::people_to_invite(&current.tenant.default_locale)
            .await?;
    Ok(Json(GovernanceWarnings {
        admins,
        single_admin: admins == 1,
        terms_ending,
        people_to_invite,
    }))
}
