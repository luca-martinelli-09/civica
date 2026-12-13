//! Le query di `http::handlers::organization_relations`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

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

/// Le relazioni dell'organizzazione nei due versi, prima le attive, coi nomi dei tipi nella
/// lingua data.
pub async fn list(organization: Uuid, locale: &str) -> laravel::Result<Vec<OrganizationLink>> {
    // SQL: unione delle relazioni delle persone e fra organizzazioni, con il nome del tipo dal jsonb i18n;
    // l'altra organizzazione nel cestino sparisce anche da qui, e torna col ripristino
    crate::sql::query(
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
    .bind(locale)
    .bind(organization)
    .all()
    .await
}
