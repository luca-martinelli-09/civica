//! Relazioni configurabili di una persona verso un'altra persona o un'organizzazione, nei due
//! versi; si chiudono con una data.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonRelation {
    pub id: Uuid,
    pub type_name: String,
    /// `outgoing`: questa persona ha la relazione verso l'altra (es. "delega al ritiro" di un
    /// genitore verso il nonno); `incoming`: è l'altra ad averla verso questa persona.
    pub direction: String,
    pub other_person_id: Option<Uuid>,
    pub other_organization_id: Option<Uuid>,
    pub other_name: String,
    pub role: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
    pub active: bool,
}

/// Relazioni di una persona, nei due versi. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/relations", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonRelation>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<PersonRelation>>> {
    let person = person.id;
    use crate::sql::Fetch as _;
    current
        .authorize(PersonRelationPolicy::view_any, ())
        .await?;
    // SQL: nome del tipo dal jsonb i18n e nome dell'altra parte scelto secondo il verso (case e coalesce su sottoquery);
    // un'organizzazione nel cestino sparisce anche da qui, e torna col ripristino
    let rows = crate::sql::query(
        "select r.id, (select coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it', (select value from jsonb_each_text(t.name_i18n) limit 1))
                       from relation_type t where t.tenant_id = r.tenant_id and t.id = r.relation_type_id) as type_name,
                case when r.person_id = $2 then 'outgoing' else 'incoming' end as direction,
                case when r.person_id = $2 then r.related_person_id else r.person_id end as other_person_id,
                case when r.person_id = $2 then r.related_organization_id end as other_organization_id,
                coalesce((select o.name from organization o where o.tenant_id = r.tenant_id and o.id = r.related_organization_id and r.person_id = $2),
                         (select p.first_name || ' ' || p.last_name from person p where p.tenant_id = r.tenant_id
                            and p.id = case when r.person_id = $2 then r.related_person_id else r.person_id end)) as other_name,
                r.role, r.valid_from, r.valid_to, r.note, (r.valid_to is null or r.valid_to >= (now() at time zone 'Europe/Rome')::date) as active
         from person_relation r where (r.person_id = $2 or r.related_person_id = $2)
           and not exists (select 1 from organization o where o.tenant_id = r.tenant_id
                           and o.id = r.related_organization_id and o.deleted_at is not null)
         order by 11 desc, r.valid_from desc",
    )
    .bind(&current.tenant.default_locale)
    .bind(person)
    .all()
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

/// Chiude oggi una relazione in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relations/{person_relation}/end", tag = "persons", params(("person_relation" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiusa"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(
    current: CurrentAccount,
    mut relation: models::PersonRelation,
) -> laravel::Result<NoContent> {
    current.authorize(PersonRelationPolicy::update, ()).await?;
    let today = from_naive(crate::tenancy::today().await?);
    if relation.valid_to.is_some_and(|to| to <= today) {
        return Err(AppError::NotFound.into());
    }
    let valid_to = today.max(relation.valid_from);
    update!(relation { valid_to }).await?;
    Ok(NoContent)
}
