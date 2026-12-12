//! Rapporti di una persona con l'ente: si aprono controllando i requisiti del tipo alla data di
//! inizio e si chiudono con una data.

use crate::http::Valid;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Request};
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::actions::custom_fields;
use crate::actions::relationships::{ENTITY, NAME};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::relationship_types::RelationshipSaved;
use crate::models::{self, PersonRelationshipPolicy};
use crate::sql::Fetch as _;
use crate::support::time::{from_naive, to_naive};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonRelationship {
    pub id: Uuid,
    pub type_name: String,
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

/// Rapporti di una persona con l'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/relationships", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<PersonRelationship>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<PersonRelationship>>> {
    let person = person.id;
    current
        .authorize(PersonRelationshipPolicy::view_any, ())
        .await?;
    // SQL: nomi dal jsonb i18n di tipo e sezione, in sottoquery correlate
    let rows = crate::sql::query_built(&format!(
        "select r.id,
                (select {NAME} from relationship_type t where t.tenant_id = r.tenant_id and t.id = r.relationship_type_id) as type_name,
                (select {NAME} from section s where s.tenant_id = r.tenant_id and s.id = r.section_id) as section_name,
                r.valid_from, r.valid_to,
                coalesce((select jsonb_agg(jsonb_build_object('id', g.id, 'name', g.first_name || ' ' || g.last_name,
                                                              'consented_at', c.consented_at at time zone 'UTC', 'declaration', c.declaration) order by c.consented_at, g.last_name)
                          from person_relationship_guardian_consent c
                          join person g on g.tenant_id = c.tenant_id and g.id = c.guardian_id
                          where c.tenant_id = r.tenant_id and c.relationship_id = r.id), '[]') as guardian_consents,
                r.note, (r.valid_to is null or r.valid_to >= (now() at time zone 'Europe/Rome')::date) as active, r.custom
         from person_relationship r where r.person_id = $2
         order by 8 desc, r.valid_from desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(person).all()
    .await?;
    let visible = custom_fields::visible_values(&current, ENTITY).await?;
    let rows = rows
        .into_iter()
        .map(|r: PersonRelationship| {
            let custom = match r.custom {
                Value::Object(m) => m.into_iter().filter(|(k, _)| visible.contains(k)).collect(),
                _ => Map::new(),
            };
            PersonRelationship {
                custom: Value::Object(custom),
                ..r
            }
        })
        .collect();
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewRelationship {
    pub relationship_type_id: Uuid,
    pub person_id: Uuid,
    pub section_id: Option<Uuid>,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
    /// Per un minore sotto l'età indicata dal tipo: i tutori che autorizzano (almeno uno; ognuno
    /// deve avere una tutela in corso e poter firmare). Con la regola `both` del tipo servono tutti
    /// quelli che possono firmare; con `one_with_declaration` tutti, o la dichiarazione.
    #[serde(default)]
    pub guardian_consent_person_ids: Vec<Uuid>,
    /// Chi autorizza dichiara che l'altro tutore è d'accordo.
    #[serde(default)]
    pub guardian_declaration: bool,
    pub note: Option<String>,
    /// Campi personalizzati dei rapporti.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub custom: Map<String, Value>,
}

fn age_on(birth: NaiveDate, day: NaiveDate) -> i32 {
    let years = day.year() - birth.year();
    if (day.month(), day.day()) < (birth.month(), birth.day()) {
        years - 1
    } else {
        years
    }
}

/// Apre un rapporto, controllando i requisiti del tipo alla data di inizio. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relationships", tag = "persons", request_body = NewRelationship,
    security(("session" = [])),
    responses((status = 201, body = RelationshipSaved),
              (status = 400, body = ErrorBody, description = "`relationship.too_young`, `relationship.birth_date_required`, `relationship.guardian_consent_required`, `relationship.guardians_missing`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<NewRelationship>,
) -> laravel::Result<Created<RelationshipSaved>> {
    let from = r
        .valid_from
        .map(to_naive)
        .unwrap_or_else(crate::tenancy::today_offline);
    if r.valid_to.is_some_and(|to| to < from_naive(from)) {
        return Err(AppError::DatesInvalid.into());
    }
    current
        .authorize(PersonRelationshipPolicy::create, ())
        .await?;
    let kind = models::RelationshipType::query()
        .filter(models::RelationshipType::id.eq(r.relationship_type_id))
        .filter(models::RelationshipType::active.eq(true))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (min_age, consent_under) = (kind.min_age, kind.guardian_consent_under);
    let birth = models::Person::query()
        .filter(models::Person::id.eq(r.person_id))
        .filter(models::Person::deleted_at.is_null())
        .filter(models::Person::merged_into_person_id.is_null())
        .first()
        .await?
        .ok_or(AppError::NotFound)?
        .birth_date
        .map(to_naive);
    let mut consents: Vec<Uuid> = Vec::new();
    if min_age.is_some() || consent_under.is_some() {
        let age = age_on(birth.ok_or(AppError::BirthDateRequired)?, from);
        if min_age.is_some_and(|min| age < i32::from(min)) {
            return Err(AppError::TooYoung.into());
        }
        if consent_under.is_some_and(|under| age < i32::from(under)) {
            consents = r.guardian_consent_person_ids.clone();
            consents.sort_unstable();
            consents.dedup();
            let signers: Vec<Uuid> = models::Guardianship::query()
                .filter(models::Guardianship::guardian_id.is_in(consents.clone()))
                .filter(models::Guardianship::ward_id.eq(r.person_id))
                .filter(models::Guardianship::is_open())
                .filter(models::Guardianship::can_sign.eq(true))
                .pluck(models::Guardianship::guardian_id)
                .await?;
            if consents.is_empty() || consents.iter().any(|g| !signers.contains(g)) {
                return Err(AppError::GuardianConsentRequired.into());
            }
            let all = crate::actions::signatures::signing_guardians(r.person_id).await?;
            let given: Vec<(Uuid, bool)> = consents
                .iter()
                .map(|g| (*g, r.guardian_declaration))
                .collect();
            if !crate::actions::signatures::complete(&kind.guardian_consent_rule, &all, &given) {
                return Err(AppError::GuardiansMissing.into());
            }
        }
    }
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let custom = custom_fields::checked(&current, ENTITY, &r.custom).await?;
    let custom: Map<String, Value> = custom.into_iter().filter(|(_, v)| !v.is_null()).collect();
    let id = create!(models::PersonRelationship {
        relationship_type_id: r.relationship_type_id,
        person_id: r.person_id,
        section_id: r.section_id,
        custom: Value::Object(custom),
        valid_from: from_naive(from),
        valid_to: r.valid_to,
        note: note.map(str::to_owned),
    })
    .await
    .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    let rows: Vec<_> = consents
        .iter()
        .map(|g| values! { relationship_id: id, guardian_id: *g, declaration: r.guardian_declaration })
        .collect();
    if !rows.is_empty() {
        db::table("person_relationship_guardian_consent")
            .insert(rows)
            .await?;
    }
    events::emit(
        "relationship.opened",
        "person_relationship",
        id,
        json!({"person_id": r.person_id}),
    )
    .await?;
    Ok(Created(RelationshipSaved { id }))
}

/// Cambia i campi personalizzati di un rapporto (`null` toglie un valore). Permesso `person.write`.
#[utoipa::path(put, path = "/person-relationships/{person_relationship}/custom", tag = "persons", params(("person_relationship" = Uuid, Path)),
    request_body = Object, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_custom(
    current: CurrentAccount,
    relationship: models::PersonRelationship,
    request: Request,
) -> laravel::Result<NoContent> {
    crate::http::require_json(request.header("content-type"))?;
    let values: Map<String, Value> = request.json()?;
    current
        .authorize(PersonRelationshipPolicy::update, ())
        .await?;
    let custom = Value::Object(custom_fields::checked(&current, ENTITY, &values).await?);
    models::PersonRelationship::query()
        .filter(models::PersonRelationship::id.eq(relationship.id))
        .update_values(db::values! { custom: db::raw!("jsonb_strip_nulls(custom || {custom})") })
        .await?;
    Ok(NoContent)
}

/// Chiude oggi un rapporto in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relationships/{person_relationship}/end", tag = "persons", params(("person_relationship" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiuso"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(
    current: CurrentAccount,
    mut relationship: models::PersonRelationship,
) -> laravel::Result<NoContent> {
    current
        .authorize(PersonRelationshipPolicy::update, ())
        .await?;
    let today = from_naive(crate::tenancy::today().await?);
    if relationship.valid_to.is_some_and(|to| to <= today) {
        return Err(AppError::NotFound.into());
    }
    let valid_to = today.max(relationship.valid_from);
    update!(relationship { valid_to }).await?;
    events::emit(
        "relationship.ended",
        "person_relationship",
        relationship.id,
        json!({}),
    )
    .await?;
    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eta_al_giorno() {
        let d = |y, m, g| NaiveDate::from_ymd_opt(y, m, g).unwrap();
        assert_eq!(age_on(d(2011, 6, 15), d(2026, 6, 14)), 14);
        assert_eq!(age_on(d(2011, 6, 15), d(2026, 6, 15)), 15);
    }
}
