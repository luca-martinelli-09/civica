//! Le occorrenze del registro a pagine, coi filtri per offerta e insegnante.

use crate::http::Query;
use laravel::http::Json;
use serde::Serialize;

use crate::actions::register::{OccurrenceRow, with_labels};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::pagination::{FilterChoice, PageQuery};
use crate::permissions::{OFFER_READ, PERSON_READ, sections};

use crate::actions::data::occurrences::PagedQuery;

/// Una pagina delle occorrenze del periodo, con le scelte dei filtri.
#[derive(Serialize, utoipa::ToSchema)]
pub struct OccurrencePage {
    pub items: Vec<OccurrenceRow>,
    /// Occorrenze in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Le offerte delle occorrenze del periodo, per nome.
    pub offers: Vec<FilterChoice>,
    /// Chi insegna nelle occorrenze del periodo, per nome.
    pub teachers: Vec<FilterChoice>,
}

/// Le occorrenze di un periodo a pagine, per ora e offerta, coi filtri del registro: chi ha
/// `person.read` o `offer.read` le vede tutte, gli altri solo le proprie come insegnante.
#[utoipa::path(get, path = "/occurrences/paged", tag = "register", params(PagedQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = OccurrencePage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PagedQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<OccurrencePage>> {
    let all = sections(current.id, &[PERSON_READ, OFFER_READ]).await?;
    let locale = &current.tenant.default_locale;
    let (rows, total) =
        crate::actions::data::occurrences::page(&q, &page, locale, current.person_id, all.clone())
            .await?;
    let (offers, teachers) =
        crate::actions::data::occurrences::filter_choices(&q, locale, current.person_id, all)
            .await?;
    Ok(Json(OccurrencePage {
        items: with_labels(rows),
        total,
        page: page.page(),
        per_page: page.per_page(),
        offers,
        teachers,
    }))
}
