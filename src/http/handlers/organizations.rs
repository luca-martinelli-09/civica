//! Organizzazioni esterne: Comuni, aziende, parrocchie, associazioni, con i dati per la fattura.

use crate::http::Query;
use crate::http::Valid;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::actions::custom_fields;
use crate::actions::media::{self, Collection};
use crate::actions::party_filters::{PartyFilters, conditions};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::person_relations::{RelationSaved, trim};
use crate::models::{self, OrganizationPolicy};
use crate::pagination::{Page, PageQuery};
use serde_json::json;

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
    /// Sede in una riga, come la legge la fattura elettronica: «Via Roma 1, 37060 Sona (VR)».
    pub address: Option<String>,
    /// Campi personalizzati (gruppi `organization`): in lettura quelli che l'account può vedere; in
    /// scrittura solo quelli che cambiano, `null` toglie il valore.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub custom: Map<String, Value>,
    /// Indirizzo della foto; cambia a ogni nuova foto. Solo in lettura.
    #[serde(default)]
    pub photo_url: Option<String>,
    /// Nel cestino da quando: la scheda si legge soltanto. Solo in lettura.
    #[serde(default)]
    #[sqlx(skip)]
    #[schema(value_type = Option<chrono::DateTime<chrono::Utc>>)]
    pub deleted_at: Option<laravel::time::Timestamp>,
    /// Unita in quest'altra organizzazione. Solo in lettura.
    #[serde(default)]
    #[sqlx(skip)]
    pub merged_into_organization_id: Option<Uuid>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OrganizationQuery {
    pub q: Option<String>,
    /// `name` (predefinito) o `kind`, con `-` davanti per l'ordine decrescente.
    pub sort: Option<String>,
}

/// Organizzazioni dell'ente, cercate per nome o codice fiscale. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations", tag = "persons", params(OrganizationQuery, PartyFilters, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<Organization>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<OrganizationQuery>,
    Query(filters): Query<PartyFilters>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<Organization>>> {
    current.authorize(OrganizationPolicy::view_any, ()).await?;
    // l'ultimo criterio è sempre l'`id`, per pagine stabili
    let order: &[(&str, bool)] = match q.sort.as_deref().unwrap_or("name") {
        "name" => &[("lower(name)", false)],
        "-name" => &[("lower(name)", true)],
        "kind" => &[
            ("kind is null", false),
            ("lower(kind)", false),
            ("lower(name)", false),
        ],
        "-kind" => &[
            ("kind is null", false),
            ("lower(kind)", true),
            ("lower(name)", false),
        ],
        _ => {
            return Err(laravel::abort_with(
                laravel::http::StatusCode::BAD_REQUEST,
                "request.invalid",
            ));
        }
    };
    let mut found = models::Organization::query().filter(models::Organization::is_current());
    for c in conditions(&current, &filters).await? {
        found = found.filter(c);
    }
    for word in q.q.as_deref().unwrap_or_default().split_whitespace() {
        found = found.filter(
            models::Organization::name.contains(word)
                | models::Organization::tax_code.contains(word)
                | models::Organization::vat_number.contains(word),
        );
    }
    let total = found.count().await?;
    for (expr, desc) in order {
        let expr = laravel::db::raw!(AssertSqlSafe(*expr));
        found = found.order_by(if *desc { expr.desc() } else { expr.asc() });
    }
    let rows = found
        .order_by(models::Organization::id.asc())
        .limit(page.per_page().into())
        .offset(u64::try_from(page.offset()).unwrap_or_default())
        .get()
        .await?;
    let ids: Vec<Uuid> = rows.iter().map(|o| o.id).collect();
    let photos = media::latest_ids(Collection::PartyPhoto, &ids).await?;
    let visible = custom_fields::visible_values(&current, ENTITY).await?;
    let items = rows
        .into_iter()
        .map(|o| {
            let id = o.id;
            visible_custom(
                Organization {
                    photo_url: media::versioned(
                        &format!("/api/organizations/{id}/photo"),
                        photos.get(&id).copied(),
                    ),
                    ..Organization::from(o)
                },
                &visible,
            )
        })
        .collect();
    Ok(Json(
        page.wrap(items, i64::try_from(total).unwrap_or(i64::MAX)),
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
    let photo = media::first(Collection::PartyPhoto, organization.id).await?;
    let visible = custom_fields::visible_values(&current, ENTITY).await?;
    Ok(Json(visible_custom(
        Organization {
            photo_url: media::url(
                &format!("/api/organizations/{}/photo", organization.id),
                photo.as_ref(),
            ),
            ..organization.into()
        },
        &visible,
    )))
}

/// Il tipo dei gruppi dei campi personalizzati delle organizzazioni.
const ENTITY: &str = "organization";

/// Solo i campi personalizzati che l'account può vedere.
fn visible_custom(
    mut o: Organization,
    visible: &std::collections::HashSet<String>,
) -> Organization {
    o.custom.retain(|k, _| visible.contains(k));
    o
}

/// I campi personalizzati salvati dopo le modifiche, controllate (`null` toglie il valore).
async fn merged_custom(
    current: &CurrentAccount,
    mut saved: Map<String, Value>,
    changes: &Map<String, Value>,
) -> laravel::Result<Value> {
    for (key, value) in custom_fields::checked(current, ENTITY, changes).await? {
        if value.is_null() {
            saved.remove(&key);
        } else {
            saved.insert(key, value);
        }
    }
    Ok(Value::Object(saved))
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
            custom: match o.custom {
                Value::Object(m) => m,
                _ => Map::new(),
            },
            photo_url: None,
            deleted_at: o.deleted_at,
            merged_into_organization_id: o.merged_into_organization_id,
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

/// La sede deve potersi dividere come la vuole la fattura elettronica; si controlla solo quando
/// cambia, così una sede scritta prima in un'altra forma non blocca le altre modifiche.
fn check_address(address: Option<&str>, before: Option<&str>) -> Result<(), AppError> {
    match address {
        Some(a) if address != before && crate::actions::invoices::split_address(a).is_none() => {
            Err(AppError::AddressInvalid)
        }
        _ => Ok(()),
    }
}

/// Nuova organizzazione. Permesso `person.write`.
#[utoipa::path(post, path = "/organizations", tag = "persons", request_body = Organization,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved), (status = 400, body = ErrorBody, description = "`structure.name_required`, `organization.address_format`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(o): Valid<Organization>,
) -> laravel::Result<Created<RelationSaved>> {
    let o = clean(o);
    current.authorize(OrganizationPolicy::create, ()).await?;
    check_address(o.address.as_deref(), None)?;
    let custom = merged_custom(&current, Map::new(), &o.custom).await?;
    let id = create!(models::Organization {
        custom,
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
    responses((status = 204, description = "Salvata"), (status = 400, body = ErrorBody, description = "`organization.address_format`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut organization: models::Organization,
    Valid(o): Valid<Organization>,
) -> laravel::Result<NoContent> {
    let o = clean(o);
    current
        .authorize(OrganizationPolicy::update, &organization)
        .await?;
    check_address(o.address.as_deref(), organization.address.as_deref())?;
    let saved = match &organization.custom {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    };
    let custom = merged_custom(&current, saved, &o.custom).await?;
    update!(organization {
        custom,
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

/// Sposta un'organizzazione nel cestino: sparisce da elenchi e ricerche, i suoi addebiti, fatture e
/// preventivi restano e si leggono. Permesso `person.write`.
#[utoipa::path(delete, path = "/organizations/{organization}", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Nel cestino"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o già nel cestino")))]
pub async fn destroy(
    current: CurrentAccount,
    mut organization: models::Organization,
) -> laravel::Result<NoContent> {
    current
        .authorize(OrganizationPolicy::update, &organization)
        .await?;
    let id = organization.id;
    update!(organization {
        deleted_at: laravel::now().timestamp(),
        deleted_by_account_id: current.id,
    })
    .await?;
    events::emit("organization.deleted", "organization", id, json!({})).await?;
    Ok(NoContent)
}
