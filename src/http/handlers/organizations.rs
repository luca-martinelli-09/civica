//! Organizzazioni esterne: Comuni, aziende, parrocchie, associazioni, con i dati per la fattura.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::person_relations::{RelationSaved, trim};
use crate::models::{self, OrganizationPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Organization {
    #[serde(default)]
    pub id: Uuid,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    /// Comune, azienda, parrocchia, associazione…
    pub kind: Option<String>,
    pub tax_code: Option<String>,
    pub vat_number: Option<String>,
    /// Codice destinatario per la fattura elettronica.
    pub sdi_code: Option<String>,
    pub pec: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    /// Indirizzo della foto; cambia a ogni nuova foto. Solo in lettura.
    #[serde(default)]
    pub photo_url: Option<String>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OrganizationQuery {
    pub q: Option<String>,
}

/// Organizzazioni dell'ente, cercate per nome o codice fiscale. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations", tag = "persons", params(OrganizationQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Organization>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<OrganizationQuery>,
) -> laravel::Result<Json<Vec<Organization>>> {
    current.authorize(OrganizationPolicy::view_any, ()).await?;
    let mut found = models::Organization::query();
    for word in q.q.as_deref().unwrap_or_default().split_whitespace() {
        found = found.filter(
            models::Organization::name.contains(word)
                | models::Organization::tax_code.contains(word)
                | models::Organization::vat_number.contains(word),
        );
    }
    let rows = found
        .order_by(laravel::db::raw!("lower(name)").asc())
        .limit(200)
        .get()
        .await?;
    let ids: Vec<Uuid> = rows.iter().map(|o| o.id).collect();
    let photos = media::latest_ids(Collection::OrganizationPhoto, &ids).await?;
    Ok(Json(
        rows.into_iter()
            .map(|o| Organization {
                photo_url: media::versioned(
                    &format!("/api/organizations/{}/photo", o.id),
                    photos.get(&o.id).copied(),
                ),
                ..Organization::from(o)
            })
            .collect(),
    ))
}

/// Scheda di un'organizzazione. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Organization), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    organization: models::Organization,
) -> laravel::Result<Json<Organization>> {
    current.authorize(OrganizationPolicy::view_any, ()).await?;
    let photo = media::first(Collection::OrganizationPhoto, organization.id).await?;
    Ok(Json(Organization {
        photo_url: media::url(
            &format!("/api/organizations/{}/photo", organization.id),
            photo.as_ref(),
        ),
        ..organization.into()
    }))
}

impl From<models::Organization> for Organization {
    fn from(o: models::Organization) -> Self {
        Self {
            id: o.id,
            name: o.name,
            kind: o.kind,
            tax_code: o.tax_code,
            vat_number: o.vat_number,
            sdi_code: o.sdi_code,
            pec: o.pec,
            email: o.email,
            phone: o.phone,
            address: o.address,
            photo_url: None,
        }
    }
}

fn clean(mut o: Organization) -> Organization {
    o.name = o.name.trim().to_owned();
    o.kind = trim(o.kind);
    o.tax_code = trim(o.tax_code).map(|c| c.to_uppercase());
    o.vat_number = trim(o.vat_number);
    o.sdi_code = trim(o.sdi_code).map(|c| c.to_uppercase());
    o.pec = trim(o.pec);
    o.email = trim(o.email);
    o.phone = trim(o.phone);
    o.address = trim(o.address);
    o
}

/// Nuova organizzazione. Permesso `person.write`.
#[utoipa::path(post, path = "/organizations", tag = "persons", request_body = Organization,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved), (status = 400, body = ErrorBody, description = "`structure.name_required`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(o): Valid<Organization>,
) -> laravel::Result<Created<RelationSaved>> {
    let o = clean(o);
    current.authorize(OrganizationPolicy::create, ()).await?;
    let id = create!(models::Organization {
        name: o.name,
        kind: o.kind,
        tax_code: o.tax_code,
        vat_number: o.vat_number,
        sdi_code: o.sdi_code,
        pec: o.pec,
        email: o.email,
        phone: o.phone,
        address: o.address,
    })
    .await?
    .id;
    Ok(Created(RelationSaved { id }))
}

/// Modifica un'organizzazione. Permesso `person.write`.
#[utoipa::path(put, path = "/organizations/{organization}", tag = "persons", params(("organization" = Uuid, Path)),
    request_body = Organization, security(("session" = [])),
    responses((status = 204, description = "Salvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut organization: models::Organization,
    Valid(o): Valid<Organization>,
) -> laravel::Result<NoContent> {
    let o = clean(o);
    current
        .authorize(OrganizationPolicy::update, &organization)
        .await?;
    update!(organization {
        name: o.name,
        kind: o.kind,
        tax_code: o.tax_code,
        vat_number: o.vat_number,
        sdi_code: o.sdi_code,
        pec: o.pec,
        email: o.email,
        phone: o.phone,
        address: o.address,
    })
    .await?;
    Ok(NoContent)
}
