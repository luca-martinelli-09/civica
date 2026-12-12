//! Relazioni fra organizzazioni (il Comune patrocina la Pro Loco) e vista unica di tutto ciò che
//! lega un'organizzazione: persone con il loro ruolo, altre organizzazioni nei due versi.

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
use crate::http::handlers::person_relations::trim;
use crate::http::handlers::structure::Saved;
use crate::models::{self, OrganizationPolicy, OrganizationRelationPolicy, RelationTarget};
use crate::support::time::from_naive;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OrganizationLink {
    pub id: Uuid,
    pub type_name: String,
    /// `outgoing`: l'organizzazione ha la relazione verso l'altra parte; `incoming`: è l'altra
    /// parte (una persona o un'organizzazione) ad averla verso di lei.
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

/// Relazioni di un'organizzazione: persone e organizzazioni, nei due versi. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/relations", tag = "persons", params(("organization" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<OrganizationLink>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    organization: models::Organization,
) -> laravel::Result<Json<Vec<OrganizationLink>>> {
    use crate::sql::Fetch as _;
    current.authorize(OrganizationPolicy::view_any, ()).await?;
    // SQL: unione delle relazioni delle persone e fra organizzazioni, con il nome del tipo dal jsonb i18n;
    // l'altra organizzazione nel cestino sparisce anche da qui, e torna col ripristino
    let rows = crate::sql::query(
        "with links as (
            select r.id, r.relation_type_id, 'incoming' as direction, r.person_id as other_person_id,
                   null::uuid as other_organization_id,
                   (select p.first_name || ' ' || p.last_name from person p where p.tenant_id = r.tenant_id and p.id = r.person_id) as other_name,
                   r.role, r.valid_from, r.valid_to, r.note
              from person_relation r where r.related_organization_id = $2
            union all
            select r.id, r.relation_type_id,
                   case when r.organization_id = $2 then 'outgoing' else 'incoming' end,
                   null::uuid,
                   case when r.organization_id = $2 then r.related_organization_id else r.organization_id end,
                   (select o.name from organization o where o.tenant_id = r.tenant_id
                      and o.id = case when r.organization_id = $2 then r.related_organization_id else r.organization_id end),
                   r.role, r.valid_from, r.valid_to, r.note
              from organization_relation r where (r.organization_id = $2 or r.related_organization_id = $2)
               and not exists (select 1 from organization o where o.tenant_id = r.tenant_id
                               and o.id = case when r.organization_id = $2 then r.related_organization_id else r.organization_id end
                               and o.deleted_at is not null)
         )
         select l.id, (select coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it', (select value from jsonb_each_text(t.name_i18n) limit 1))
                       from relation_type t where t.id = l.relation_type_id) as type_name,
                l.direction, l.other_person_id, l.other_organization_id, l.other_name, l.role,
                l.valid_from, l.valid_to, l.note, (l.valid_to is null or l.valid_to >= (now() at time zone 'Europe/Rome')::date) as active
         from links l order by 11 desc, l.valid_from desc",
    )
    .bind(&current.tenant.default_locale)
    .bind(organization.id)
    .all()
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

/// Chiude oggi una relazione in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/organization-relations/{organization_relation}/end", tag = "persons", params(("organization_relation" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiusa"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(
    current: CurrentAccount,
    mut relation: models::OrganizationRelation,
) -> laravel::Result<NoContent> {
    current
        .authorize(OrganizationRelationPolicy::update, ())
        .await?;
    let today = from_naive(crate::tenancy::today().await?);
    if relation.valid_to.is_some_and(|to| to <= today) {
        return Err(AppError::NotFound.into());
    }
    let valid_to = today.max(relation.valid_from);
    update!(relation { valid_to }).await?;
    Ok(NoContent)
}
