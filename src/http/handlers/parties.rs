//! Anagrafica unica: persone e organizzazioni in un solo elenco, con ricerca, filtro per tipo e
//! pagine. Le schede restano `/persons/{id}` e `/organizations/{id}`.

use std::collections::HashMap;

use crate::http::Query;
use laravel::db;
use laravel::http::{Json, StatusCode};
use laravel::prelude::Authorizable;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::actions::party_filters::{PartyFilters, conditions};
use crate::actions::persons::like_escape;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, PersonPolicy};
use crate::pagination::{Page, PageQuery};

#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PartyKind {
    Person,
    Organization,
}

impl PartyKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Organization => "organization",
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PartyRow {
    pub id: Uuid,
    pub kind: PartyKind,
    /// «Cognome Nome» per le persone, il nome per le organizzazioni.
    pub display_name: String,
    pub tax_code: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    /// Indirizzo della foto; cambia a ogni nuova foto.
    pub photo_url: Option<String>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartyQuery {
    /// Cerca nel nome, nel codice fiscale, nell'email e nel telefono.
    pub q: Option<String>,
    /// Solo persone o solo organizzazioni; assente = tutti.
    #[param(nullable)]
    pub kind: Option<PartyKind>,
    /// `name` (predefinito) o `-name` per l'ordine inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Anagrafica unica: persone (non archiviate, non nel cestino, non unite) e organizzazioni, per
/// nome. Permesso `person.read`; le persone fuori dalla portata dell'operatore non compaiono.
#[utoipa::path(get, path = "/parties", tag = "persons", params(PartyQuery, PartyFilters, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<PartyRow>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
    Query(query): Query<PartyQuery>,
    Query(filters): Query<PartyFilters>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<PartyRow>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let desc = match query.sort.as_deref() {
        None | Some("name") => false,
        Some("-name") => true,
        Some(_) => {
            return Err(laravel::abort_with(
                StatusCode::BAD_REQUEST,
                "request.invalid",
            ));
        }
    };
    let mut found = models::Party::query()
        .filter(models::Party::archived_at.is_null() & models::Party::deleted_at.is_null())
        .filter(db::raw!(
            "not exists (select 1 from person p where p.tenant_id = party.tenant_id
                         and p.id = party.id and p.merged_into_person_id is not null)"
        ));
    if let Some(kind) = query.kind {
        found = found.filter(models::Party::kind.eq(kind.as_str()));
    }
    for word in query.q.as_deref().unwrap_or_default().split_whitespace() {
        let like = format!("%{}%", like_escape(word));
        found = found.filter(
            db::raw!("display_name ilike {like}")
                | models::Party::tax_code.contains(word)
                | models::Party::email.contains(word)
                | models::Party::phone.contains(word),
        );
    }
    for c in conditions(&current, &filters).await? {
        found = found.filter(c);
    }
    let total = found.count().await?;
    let name = db::raw!("lower(display_name)");
    let rows = found
        .order_by(if desc { name.desc() } else { name.asc() })
        .order_by(models::Party::id.asc())
        .limit(page.per_page().into())
        .offset(u64::try_from(page.offset()).unwrap_or_default())
        .get()
        .await?;
    let photos = photos(&rows).await?;
    let items = rows
        .into_iter()
        .map(|p| {
            let kind = if p.kind == "organization" {
                PartyKind::Organization
            } else {
                PartyKind::Person
            };
            let base = match kind {
                PartyKind::Person => format!("/api/persons/{}/photo", p.id),
                PartyKind::Organization => format!("/api/organizations/{}/photo", p.id),
            };
            PartyRow {
                photo_url: media::versioned(&base, photos.get(&p.id).copied()),
                id: p.id,
                kind,
                display_name: p.display_name,
                tax_code: p.tax_code,
                email: p.email,
                phone: p.phone,
            }
        })
        .collect();
    Ok(Json(
        page.wrap(items, i64::try_from(total).unwrap_or(i64::MAX)),
    ))
}

/// L'ultima foto di ogni soggetto.
async fn photos(rows: &[models::Party]) -> laravel::Result<HashMap<Uuid, Uuid>> {
    let ids: Vec<Uuid> = rows.iter().map(|p| p.id).collect();
    media::latest_ids(Collection::PartyPhoto, &ids).await
}

/// I comuni di residenza delle persone, per il filtro dell'anagrafica: quelli scritti, senza
/// badare alle maiuscole, dal più frequente. Permesso `person.read`.
#[utoipa::path(get, path = "/parties/cities", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<String>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn cities(current: CurrentAccount) -> laravel::Result<Json<Vec<String>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    // SQL: raggruppa su un'espressione
    use crate::sql::Fetch;
    let rows: Vec<(String,)> = crate::sql::query(
        "select min(trim(city)) from person
          where deleted_at is null and merged_into_person_id is null and archived_at is null
            and coalesce(trim(city), '') <> ''
          group by lower(trim(city)) order by count(*) desc, min(trim(city)) limit 500",
    )
    .all()
    .await?;
    Ok(Json(rows.into_iter().map(|(c,)| c).collect()))
}
