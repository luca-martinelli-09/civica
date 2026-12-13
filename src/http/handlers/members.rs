//! Il libro soci a pagine: filtri, ordine e conteggio dall'API, per la pagina Soci. L'elenco
//! intero senza pagine (scelte, scheda della persona) resta `/memberships`.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actions::data::memberships::Member;
use crate::actions::memberships::MemberFilters;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::MembershipPolicy;
use crate::pagination::{Page, PageQuery};

/// L'ordine dell'elenco; `-` davanti per l'inverso.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
pub enum MemberSort {
    #[serde(rename = "number")]
    Number,
    #[serde(rename = "-number")]
    NumberDesc,
    #[serde(rename = "name")]
    Name,
    #[serde(rename = "-name")]
    NameDesc,
    #[serde(rename = "category")]
    Category,
    #[serde(rename = "-category")]
    CategoryDesc,
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "-status")]
    StatusDesc,
    #[serde(rename = "admitted")]
    Admitted,
    #[serde(rename = "-admitted")]
    AdmittedDesc,
    #[serde(rename = "covered")]
    Covered,
    #[serde(rename = "-covered")]
    CoveredDesc,
}

impl MemberSort {
    /// Sulle colonne di `MEMBER_SELECT` (`s`), sempre chiuso da `s.id` per pagine stabili.
    fn sql(self) -> &'static str {
        match self {
            Self::Number => "s.legal_entity_id, s.member_number, s.id",
            Self::NumberDesc => "s.legal_entity_id, s.member_number desc, s.id",
            Self::Name => "lower(coalesce(s.last_name, s.name)), lower(s.first_name), s.id",
            Self::NameDesc => {
                "lower(coalesce(s.last_name, s.name)) desc, lower(s.first_name) desc, s.id"
            }
            Self::Category => "s.category, s.member_number, s.id",
            Self::CategoryDesc => "s.category desc, s.member_number, s.id",
            Self::Status => "s.status_label nulls last, s.member_number, s.id",
            Self::StatusDesc => "s.status_label desc nulls last, s.member_number, s.id",
            Self::Admitted => "s.admitted_on nulls last, s.member_number, s.id",
            Self::AdmittedDesc => "s.admitted_on desc nulls last, s.member_number, s.id",
            Self::Covered => "s.covered_until nulls last, s.member_number, s.id",
            Self::CoveredDesc => "s.covered_until desc nulls last, s.member_number, s.id",
        }
    }
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MembersQuery {
    #[param(nullable)]
    pub legal_entity_id: Option<Uuid>,
    /// Ordine; predefinito `number` (per entità e numero).
    #[param(nullable, inline)]
    pub sort: Option<MemberSort>,
}

/// Libro soci a pagine, coi filtri e l'ordine delle colonne. Permesso `person.read`.
#[utoipa::path(get, path = "/members", tag = "members", params(MembersQuery, MemberFilters, PageQuery),
    security(("session" = [])),
    responses((status = 200, body = Page<Member>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<MembersQuery>,
    Query(filters): Query<MemberFilters>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<Member>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let order = q.sort.unwrap_or(MemberSort::Number).sql();
    let (rows, total) = crate::actions::data::members::page(
        &page,
        &filters,
        &current.tenant.default_locale,
        q.legal_entity_id,
        order,
    )
    .await?;
    Ok(Json(
        page.wrap(rows.into_iter().map(|r| r.row).collect(), total),
    ))
}
