//! Relazioni configurabili di una persona verso un'altra persona o un'organizzazione, nei due
//! versi; si chiudono con una data.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::actions::data::person_relations::PersonRelation;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, PersonRelationPolicy, RelationTarget};
use crate::support::time::from_naive;

pub(crate) fn trim(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RelationSaved {
    pub id: Uuid,
}

/// Relazioni di una persona, nei due versi. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/relations", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonRelation>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<PersonRelation>>> {
    let person = person.id;
    current
        .authorize(PersonRelationPolicy::view_any, ())
        .await?;
    let rows = crate::actions::data::person_relations::list(&current.tenant.default_locale, person)
        .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewRelation {
    pub relation_type_id: Uuid,
    pub person_id: Uuid,
    /// Uno solo, secondo il destinatario del tipo.
    pub related_person_id: Option<Uuid>,
    pub related_organization_id: Option<Uuid>,
    /// Ruolo nella relazione (es. "Assessore allo sport").
    pub role: Option<String>,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
    pub note: Option<String>,
}

/// Nuova relazione. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relations", tag = "persons", request_body = NewRelation,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved),
              (status = 400, body = ErrorBody, description = "`relation.target_mismatch`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<NewRelation>,
) -> laravel::Result<Created<RelationSaved>> {
    let from = r
        .valid_from
        .unwrap_or_else(|| from_naive(crate::tenancy::today_offline()));
    if r.valid_to.is_some_and(|to| to < from) {
        return Err(AppError::DatesInvalid.into());
    }
    current.authorize(PersonRelationPolicy::create, ()).await?;
    let kind = models::RelationType::query()
        .filter(models::RelationType::id.eq(r.relation_type_id))
        .filter(models::RelationType::active.eq(true))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let fits = match kind.target {
        RelationTarget::Person => {
            r.related_person_id.is_some() && r.related_organization_id.is_none()
        }
        RelationTarget::Organization => {
            r.related_organization_id.is_some() && r.related_person_id.is_none()
        }
    };
    if !fits || kind.source != RelationTarget::Person || r.related_person_id == Some(r.person_id) {
        return Err(AppError::RelationTargetMismatch.into());
    }
    // solo persone che chi scrive vede: la chiave esterna accetterebbe anche le altre
    for person in [Some(r.person_id), r.related_person_id]
        .into_iter()
        .flatten()
    {
        models::Person::find(person)
            .await?
            .ok_or(AppError::NotFound)?;
    }
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let id = create!(models::PersonRelation {
        relation_type_id: r.relation_type_id,
        person_id: r.person_id,
        related_person_id: r.related_person_id,
        related_organization_id: r.related_organization_id,
        role: trim(r.role),
        valid_from: from,
        valid_to: r.valid_to,
        note: note.map(str::to_owned),
    })
    .await
    .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    events::emit(
        "relation.created",
        "person_relation",
        id,
        json!({"person_id": r.person_id}),
    )
    .await?;
    Ok(Created(RelationSaved { id }))
}

/// Elimina una relazione inserita per errore; per una finita c'è la chiusura. Permesso `person.write`.
#[utoipa::path(delete, path = "/person-relations/{person_relation}", tag = "persons", params(("person_relation" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(PersonRelationPolicy::update, ()).await?;
    removals::remove("person_relation", id, "in_use").await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RelationChange {
    /// Ruolo nella relazione (es. "Assessore allo sport").
    pub role: Option<String>,
    #[schema(value_type = NaiveDate)]
    pub valid_from: laravel::time::civil::Date,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
    pub note: Option<String>,
}

/// Corregge ruolo, date e nota di una relazione; tipo e persone no: si elimina e si rifà. Permesso
/// `person.write`.
#[utoipa::path(put, path = "/person-relations/{person_relation}", tag = "persons", params(("person_relation" = Uuid, Path)),
    request_body = RelationChange, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut relation: models::PersonRelation,
    Valid(r): Valid<RelationChange>,
) -> laravel::Result<NoContent> {
    if r.valid_to.is_some_and(|to| to < r.valid_from) {
        return Err(AppError::DatesInvalid.into());
    }
    current.authorize(PersonRelationPolicy::update, ()).await?;
    save!(relation {
        role: trim(r.role),
        valid_from: r.valid_from,
        valid_to: r.valid_to,
        note: trim(r.note),
    })
    .await?;
    Ok(NoContent)
}
