//! Relazioni fra organizzazioni (il Comune patrocina la Pro Loco) e vista unica di tutto ciò che
//! lega un'organizzazione: persone con il loro ruolo, altre organizzazioni nei due versi.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::data::organization_relations::OrganizationLink;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::person_relations::{RelationChange, trim};
use crate::http::handlers::structure::Saved;
use crate::models::{self, OrganizationPolicy, OrganizationRelationPolicy, RelationTarget};
use crate::support::time::from_naive;

/// Relazioni di un'organizzazione: persone e organizzazioni, nei due versi. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/relations", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<OrganizationLink>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    organization: models::Organization,
) -> laravel::Result<Json<Vec<OrganizationLink>>> {
    current.authorize(OrganizationPolicy::view_any, ()).await?;
    let rows = crate::actions::data::organization_relations::list(
        organization.id,
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewOrganizationRelation {
    pub relation_type_id: Uuid,
    pub organization_id: Uuid,
    pub related_organization_id: Uuid,
    /// Ruolo nella relazione (es. "Patrocinatore").
    pub role: Option<String>,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
    pub note: Option<String>,
}

/// Nuova relazione fra due organizzazioni. Permesso `person.write`.
#[utoipa::path(post, path = "/organization-relations", tag = "persons", request_body = NewOrganizationRelation,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`relation.target_mismatch`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<NewOrganizationRelation>,
) -> laravel::Result<Created<Saved>> {
    current
        .authorize(OrganizationRelationPolicy::create, ())
        .await?;
    let kind = models::RelationType::query()
        .filter(models::RelationType::id.eq(r.relation_type_id))
        .filter(models::RelationType::active.eq(true))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if kind.source != RelationTarget::Organization
        || kind.target != RelationTarget::Organization
        || r.organization_id == r.related_organization_id
    {
        return Err(AppError::RelationTargetMismatch.into());
    }
    let id = create!(models::OrganizationRelation {
        relation_type_id: r.relation_type_id,
        organization_id: r.organization_id,
        related_organization_id: r.related_organization_id,
        role: trim(r.role),
        valid_from: r
            .valid_from
            .unwrap_or_else(|| from_naive(crate::tenancy::today_offline())),
        note: trim(r.note),
    })
    .await
    .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    events::emit(
        "relation.created",
        "organization_relation",
        id,
        json!({"organization_id": r.organization_id}),
    )
    .await?;
    Ok(Created(Saved { id }))
}

/// Elimina una relazione inserita per errore; per una finita c'è la chiusura. Permesso `person.write`.
#[utoipa::path(delete, path = "/organization-relations/{organization_relation}", tag = "persons", params(("organization_relation" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current
        .authorize(OrganizationRelationPolicy::update, ())
        .await?;
    removals::remove("organization_relation", id, "in_use").await?;
    Ok(NoContent)
}

/// Corregge ruolo, date e nota di una relazione; tipo e persone no: si elimina e si rifà. Permesso
/// `person.write`.
#[utoipa::path(put, path = "/organization-relations/{organization_relation}", tag = "persons", params(("organization_relation" = Uuid, Path)),
    request_body = RelationChange, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut relation: models::OrganizationRelation,
    Valid(r): Valid<RelationChange>,
) -> laravel::Result<NoContent> {
    if r.valid_to.is_some_and(|to| to < r.valid_from) {
        return Err(AppError::DatesInvalid.into());
    }
    current
        .authorize(OrganizationRelationPolicy::update, ())
        .await?;
    save!(relation {
        role: trim(r.role),
        valid_from: r.valid_from,
        valid_to: r.valid_to,
        note: trim(r.note),
    })
    .await?;
    Ok(NoContent)
}
