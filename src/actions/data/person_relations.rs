//! Le query di `http::handlers::person_relations`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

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

/// Le relazioni di una persona, nei due versi, prima quelle in corso.
pub async fn list(locale: &str, person: Uuid) -> laravel::Result<Vec<PersonRelation>> {
    // SQL: nome del tipo dal jsonb i18n e nome dell'altra parte scelto secondo il verso (case e coalesce su sottoquery);
    // un'organizzazione nel cestino sparisce anche da qui, e torna col ripristino
    crate::sql::query(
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
    .bind(locale)
    .bind(person)
    .all()
    .await
}
