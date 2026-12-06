//! Copertura assicurativa dei volontari di oggi (il registro dei volontari è l'esportazione dei
//! rapporti).

use crate::sql::Fetch as _;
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
    // SQL: `union all` con `count(distinct)` e la ricerca nell'array jsonb delle coperture
    let (volunteers, insured): (i64, bool) = crate::sql::query(
        "select (select count(distinct person_id) from (
                    select r.person_id from person_relationship r
                    join relationship_type t on t.tenant_id = r.tenant_id and t.id = r.relationship_type_id
                    where t.code = 'volontario' and r.valid_from <= (now() at time zone 'Europe/Rome')::date
                      and (r.valid_to is null or r.valid_to >= (now() at time zone 'Europe/Rome')::date)
                    union all
                    select g.person_id from engagement g
                    where g.classification = 'volunteer' and g.valid_from <= (now() at time zone 'Europe/Rome')::date
                      and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)) v),
                exists (select 1 from insurance_policy where covers @> jsonb_build_array('volunteers')
                        and valid_from <= (now() at time zone 'Europe/Rome')::date and valid_to >= (now() at time zone 'Europe/Rome')::date)",
    ).one()
    .await?;
    Ok(Json(VolunteerCoverage {
        volunteers,
        insured,
    }))
}
