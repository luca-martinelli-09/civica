//! Copertura assicurativa dei volontari di oggi (il registro dei volontari è l'esportazione dei
//! rapporti).

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::auth::CurrentAccount;
use crate::models::StaffPolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct VolunteerCoverage {
    /// Persone con un rapporto da volontario (codice `volontario`) o un incarico da volontario
    /// in corso oggi.
    pub volunteers: i64,
    /// Una polizza valida oggi copre i volontari.
    pub insured: bool,
}

/// Se i volontari di oggi sono coperti da una polizza: l'avviso sta con le polizze, perché i
/// volontari vanno assicurati (art. 18 CTS). Permesso `person.read`.
#[utoipa::path(get, path = "/volunteer-coverage", tag = "staff", security(("session" = [])),
    responses((status = 200, body = VolunteerCoverage)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<VolunteerCoverage>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    let (volunteers, insured) = crate::actions::data::volunteer_coverage::coverage().await?;
    Ok(Json(VolunteerCoverage {
        volunteers,
        insured,
    }))
}
