//! Le query di `http::handlers::person_relationships`.

use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::{self, values};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::relationships::NAME;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonRelationship {
    pub id: Uuid,
    pub type_name: String,
    pub section_id: Option<Uuid>,
    pub section_name: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    /// I tutori che hanno autorizzato un minore.
    #[schema(value_type = Vec<RelationshipConsent>)]
    pub guardian_consents: sqlx::types::Json<Vec<RelationshipConsent>>,
    pub note: Option<String>,
    pub active: bool,
    /// Campi personalizzati dei rapporti, solo quelli che l'account può leggere.
    #[schema(value_type = Object)]
    pub custom: Value,
}

/// Un tutore che ha autorizzato il rapporto di un minore, e quando.
#[derive(Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct RelationshipConsent {
    pub id: Uuid,
    pub name: String,
    pub consented_at: DateTime<Utc>,
    /// Ha dichiarato che l'altro tutore è d'accordo.
    #[serde(default)]
    pub declaration: bool,
}

/// I rapporti della persona, prima gli attivi, coi nomi nella lingua data.
pub async fn list(person: Uuid, locale: &str) -> laravel::Result<Vec<PersonRelationship>> {
    // SQL: nomi dal jsonb i18n di tipo e sezione, in sottoquery correlate
    crate::sql::query_built(&format!(
        "select r.id,
                (select {NAME} from relationship_type t where t.tenant_id = r.tenant_id and t.id = r.relationship_type_id) as type_name, r.section_id,
                (select {NAME} from section s where s.tenant_id = r.tenant_id and s.id = r.section_id) as section_name,
                r.valid_from, r.valid_to,
                coalesce((select jsonb_agg(jsonb_build_object('id', g.id, 'name', g.first_name || ' ' || g.last_name,
                                                              'consented_at', c.consented_at at time zone 'UTC', 'declaration', c.declaration) order by c.consented_at, g.last_name)
                          from person_relationship_guardian_consent c
                          join person g on g.tenant_id = c.tenant_id and g.id = c.guardian_id
                          where c.tenant_id = r.tenant_id and c.relationship_id = r.id), '[]') as guardian_consents,
                r.note, (r.valid_to is null or r.valid_to >= (now() at time zone 'Europe/Rome')::date) as active, r.custom
         from person_relationship r where r.person_id = $2
         order by active desc, r.valid_from desc"
    ))
    .bind(locale)
    .bind(person)
    .all()
    .await
}

/// Registra i tutori che hanno autorizzato il rapporto.
pub async fn record_consents(
    relationship: Uuid,
    consents: &[Uuid],
    declaration: bool,
) -> laravel::Result<()> {
    let rows: Vec<_> = consents
        .iter()
        .map(|g| values! { relationship_id: relationship, guardian_id: *g, declaration: declaration })
        .collect();
    if !rows.is_empty() {
        db::table("person_relationship_guardian_consent")
            .insert(rows)
            .await?;
    }
    Ok(())
}

/// Se un tutore ha autorizzato il rapporto.
pub async fn has_consents(relationship: Uuid) -> laravel::Result<bool> {
    db::table("person_relationship_guardian_consent")
        .filter(db::col("relationship_id").eq(relationship))
        .exists()
        .await
}
