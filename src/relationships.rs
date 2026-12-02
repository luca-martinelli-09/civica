//! Rapporti con l'ente oltre al socio (staff, volontario, animatore), con i requisiti del tipo:
//! età minima e, sotto una certa età, l'autorizzazione di un tutore che può firmare.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate};
use laravel::auth::Authorizable as _;
use laravel::db;
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::custom_fields::{self, PrivacyClass};
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, PersonRelationshipPolicy, RelationshipTypePolicy};
use crate::support::time::{from_naive, to_naive};
use crate::tabular::{Cell, Table};

const ENTITY: &str = "relationship";
const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct RelationshipType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub min_age: Option<i16>,
    pub guardian_consent_under: Option<i16>,
    pub active: bool,
}

/// Tipi di rapporto dell'ente. Servono a chi assegna i rapporti: permesso `person.read`.
#[utoipa::path(get, path = "/relationship-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<RelationshipType>)))]
pub async fn types(current: CurrentAccount) -> Result<Json<Vec<RelationshipType>>, AppError> {
    current
        .authorize(RelationshipTypePolicy::view_any, ())
        .await?;
    let rows = db::table("relationship_type")
        .select(["id", "code"])
        .add_select([models::name_in(&current.tenant.default_locale).alias("name")])
        .add_select(["min_age", "guardian_consent_under", "active"])
        .order_by(db::raw!("not active").asc())
        .order_by("name")
        .get()
        .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RelationshipTypeInput {
    pub code: String,
    pub name: String,
    pub min_age: Option<i16>,
    pub guardian_consent_under: Option<i16>,
    pub active: bool,
}

fn validate_type(t: &RelationshipTypeInput) -> Result<(String, String), AppError> {
    let code = t.code.trim().to_lowercase();
    let ok = code
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    let name = t.name.trim();
    if name.is_empty() {
        return Err(AppError::NameRequired);
    }
    if t.min_age.is_some_and(|a| !(0..=120).contains(&a))
        || t.guardian_consent_under
            .is_some_and(|a| !(0..=18).contains(&a))
    {
        return Err(AppError::AgeInvalid);
    }
    Ok((code, name.to_owned()))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RelationshipSaved {
    pub id: Uuid,
}

/// Nuovo tipo di rapporto. Permesso `structure.manage`.
#[utoipa::path(post, path = "/relationship-types", tag = "persons", request_body = RelationshipTypeInput,
    security(("session" = [])),
    responses((status = 201, body = RelationshipSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `relationship.age_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_type(
    current: CurrentAccount,
    Json(t): Json<RelationshipTypeInput>,
) -> Result<(StatusCode, Json<RelationshipSaved>), AppError> {
    let (code, name) = validate_type(&t)?;
    current
        .authorize(RelationshipTypePolicy::create, ())
        .await?;
    let mut name_i18n = Map::new();
    name_i18n.insert(current.tenant.default_locale.clone(), name.into());
    let id = create!(models::RelationshipType {
        code,
        name_i18n: Value::Object(name_i18n),
        min_age: t.min_age,
        guardian_consent_under: t.guardian_consent_under,
        active: t.active,
    })
    .await
    .map_err(code_taken)?
    .id;
    Ok((StatusCode::CREATED, Json(RelationshipSaved { id })))
}

/// Modifica un tipo di rapporto. Permesso `structure.manage`.
#[utoipa::path(put, path = "/relationship-types/{relationship_type}", tag = "persons", params(("relationship_type" = Uuid, Path)),
    request_body = RelationshipTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_type(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<RelationshipTypeInput>,
) -> Result<StatusCode, AppError> {
    let (code, name) = validate_type(&t)?;
    let mut kind = models::RelationshipType::find_or_fail(id).await?;
    current
        .authorize(RelationshipTypePolicy::update, &kind)
        .await?;
    let mut name_i18n = kind.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), name.into());
    }
    update!(kind {
        code,
        name_i18n,
        min_age: t.min_age,
        guardian_consent_under: t.guardian_consent_under,
        active: t.active,
    })
    .await
    .map_err(code_taken)?;
    Ok(StatusCode::NO_CONTENT)
}

fn code_taken(e: laravel::Error) -> AppError {
    match crate::sql::is_unique_violation(&e) {
        true => AppError::CodeTaken,
        false => e.into(),
    }
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonRelationship {
    pub id: Uuid,
    pub type_name: String,
    pub section_name: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    /// Tutore che ha autorizzato un minore.
    pub guardian_consent_name: Option<String>,
    pub note: Option<String>,
    pub active: bool,
    /// Campi personalizzati dei rapporti, solo quelli che l'account può leggere.
    #[schema(value_type = Object)]
    pub custom: Value,
}

/// Rapporti di una persona con l'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/relationships", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<PersonRelationship>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<PersonRelationship>>, AppError> {
    current
        .authorize(PersonRelationshipPolicy::view_any, ())
        .await?;
    // SQL: nomi dal jsonb i18n di tipo e sezione, in sottoquery correlate
    let rows = crate::sql::query_built(&format!(
        "select r.id,
                (select {NAME} from relationship_type t where t.tenant_id = r.tenant_id and t.id = r.relationship_type_id) as type_name,
                (select {NAME} from section s where s.tenant_id = r.tenant_id and s.id = r.section_id) as section_name,
                r.valid_from, r.valid_to,
                (select g.first_name || ' ' || g.last_name from person g where g.tenant_id = r.tenant_id and g.id = r.guardian_consent_person_id) as guardian_consent_name,
                r.note, (r.valid_to is null or r.valid_to >= current_date) as active, r.custom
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewRelationship {
    pub relationship_type_id: Uuid,
    pub person_id: Uuid,
    pub section_id: Option<Uuid>,
    pub valid_from: Option<NaiveDate>,
    pub valid_to: Option<NaiveDate>,
    /// Per un minore sotto l'età indicata dal tipo: il tutore che autorizza (deve poter firmare).
    pub guardian_consent_person_id: Option<Uuid>,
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
              (status = 400, body = ErrorBody, description = "`relationship.too_young`, `relationship.birth_date_required`, `relationship.guardian_consent_required`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn open(
    current: CurrentAccount,
    Json(r): Json<NewRelationship>,
) -> Result<(StatusCode, Json<RelationshipSaved>), AppError> {
    let from = r.valid_from.unwrap_or_else(crate::tenancy::today_offline);
    if r.valid_to.is_some_and(|to| to < from) {
        return Err(AppError::DatesInvalid);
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
    let mut consent = None;
    if min_age.is_some() || consent_under.is_some() {
        let age = age_on(birth.ok_or(AppError::BirthDateRequired)?, from);
        if min_age.is_some_and(|min| age < i32::from(min)) {
            return Err(AppError::TooYoung);
        }
        if consent_under.is_some_and(|under| age < i32::from(under)) {
            let guardian = r
                .guardian_consent_person_id
                .ok_or(AppError::GuardianConsentRequired)?;
            let can_sign = models::Guardianship::query()
                .filter(models::Guardianship::guardian_id.eq(guardian))
                .filter(models::Guardianship::ward_id.eq(r.person_id))
                .filter(models::Guardianship::is_open())
                .filter(models::Guardianship::can_sign.eq(true))
                .exists()
                .await?;
            if !can_sign {
                return Err(AppError::GuardianConsentRequired);
            }
            consent = Some(guardian);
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
        valid_to: r.valid_to.map(from_naive),
        guardian_consent_person_id: consent,
        guardian_consent_at: consent.map(|_| laravel::now().timestamp()),
        note: note.map(str::to_owned),
    })
    .await
    .map_err(|e| match crate::sql::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    events::emit(
        "relationship.opened",
        "person_relationship",
        id,
        json!({"person_id": r.person_id}),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(RelationshipSaved { id })))
}

/// Cambia i campi personalizzati di un rapporto (`null` toglie un valore). Permesso `person.write`.
#[utoipa::path(put, path = "/person-relationships/{person_relationship}/custom", tag = "persons", params(("person_relationship" = Uuid, Path)),
    request_body = Object, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_custom(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(values): Json<Map<String, Value>>,
) -> Result<StatusCode, AppError> {
    current
        .authorize(PersonRelationshipPolicy::update, ())
        .await?;
    let custom = Value::Object(custom_fields::checked(&current, ENTITY, &values).await?);
    let updated = models::PersonRelationship::query()
        .filter(models::PersonRelationship::id.eq(id))
        .update_values(db::values! { custom: db::raw!("jsonb_strip_nulls(custom || {custom})") })
        .await?;
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Chiude oggi un rapporto in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relationships/{person_relationship}/end", tag = "persons", params(("person_relationship" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiuso"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current
        .authorize(PersonRelationshipPolicy::update, ())
        .await?;
    let today = from_naive(crate::tenancy::today().await?);
    let mut relationship = models::PersonRelationship::query()
        .filter(models::PersonRelationship::id.eq(id))
        .filter(
            models::PersonRelationship::valid_to.is_null()
                | models::PersonRelationship::valid_to.gt(today),
        )
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let valid_to = today.max(relationship.valid_from);
    update!(relationship { valid_to }).await?;
    events::emit("relationship.ended", "person_relationship", id, json!({})).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// I filtri dell'esportazione dei rapporti.
pub(crate) struct RelationshipFilter {
    pub type_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    /// Il periodo: i rapporti in corso almeno un giorno; senza, quelli in corso oggi.
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// Aggiunge gli incarichi dello staff classificati da volontario.
    pub volunteer_engagements: bool,
}

/// L'elenco dei rapporti con i dati della persona e i campi personalizzati dei rapporti che
/// l'account legge (senza account, quando lo prepara il worker: solo quelli comuni). È anche il
/// registro dei volontari: basta scegliere il tipo di rapporto.
pub(crate) async fn relationships_table(
    current: Option<&CurrentAccount>,
    locale: &str,
    f: &RelationshipFilter,
) -> Result<Table, AppError> {
    let all = custom_fields::defs_of(locale, ENTITY).await?;
    let fields: Vec<custom_fields::FieldDef> = match current {
        Some(current) => custom_fields::readable(current, all).await?,
        None => all
            .into_iter()
            .filter(|d| d.privacy_class == PrivacyClass::Common)
            .collect(),
    }
    .into_iter()
    .filter(|d| d.active && d.privacy_class != PrivacyClass::Special)
    .collect();
    let today = crate::tenancy::today().await?;
    // SQL: union dei rapporti con gli incarichi da volontario, nomi dal jsonb i18n
    let rows: Vec<RelationshipRow> = crate::sql::query_built(&format!(
        "select p.last_name, p.first_name, p.tax_code, p.birth_date,
                nullif(concat_ws(' ', p.street, p.postal_code, p.city, p.province), '') as residence,
                x.kind, x.section, x.valid_from, x.valid_to, x.note, x.custom
         from (select r.person_id,
                      (select {NAME} from relationship_type t where t.tenant_id = r.tenant_id and t.id = r.relationship_type_id) as kind,
                      (select {NAME} from section s where s.tenant_id = r.tenant_id and s.id = r.section_id) as section,
                      r.valid_from, r.valid_to, r.note, r.custom
               from person_relationship r
               where ($2::uuid is null or r.relationship_type_id = $2) and ($3::uuid is null or r.section_id = $3)
                 and r.valid_from <= $5 and (r.valid_to is null or r.valid_to >= $4)
               union all
               select g.person_id, 'Incarico da volontario', null, g.valid_from, g.valid_to, null, '{{}}'::jsonb
               from engagement g
               where $6 and g.classification = 'volunteer' and g.valid_from <= $5 and (g.valid_to is null or g.valid_to >= $4)) x
         join person p on p.tenant_id = app_tenant() and p.id = x.person_id
         where p.deleted_at is null
         order by p.last_name, p.first_name, x.valid_from"
    ))
    .bind(locale)
    .bind(f.type_id)
    .bind(f.section_id)
    .bind(f.from.unwrap_or(today))
    .bind(f.to.unwrap_or(today))
    .bind(f.volunteer_engagements).all()
    .await?;
    let labels = crate::person_io::option_labels(locale).await?;
    let headers = [
        "Cognome",
        "Nome",
        "Codice fiscale",
        "Nascita",
        "Residenza",
        "Rapporto",
        "Sezione",
        "Dal",
        "Al",
        "Note",
    ]
    .map(String::from)
    .into_iter()
    .chain(fields.iter().map(|d| d.label.clone()))
    .collect();
    let rows = rows
        .into_iter()
        .map(|r| {
            let base = [
                Cell::Text(r.last_name),
                Cell::Text(r.first_name),
                r.tax_code.into(),
                r.birth_date.into(),
                r.residence.into(),
                r.kind.into(),
                r.section.into(),
                Cell::Date(r.valid_from),
                r.valid_to.into(),
                r.note.into(),
            ];
            let custom = fields.iter().map(|d| {
                crate::person_io::custom_cell(locale, &labels, d, &r.custom[d.key.as_str()])
            });
            base.into_iter().chain(custom).collect()
        })
        .collect();
    Ok(Table {
        name: format!("rapporti-{today}"),
        headers,
        rows,
        archival: false,
    })
}

#[derive(sqlx::FromRow)]
struct RelationshipRow {
    last_name: String,
    first_name: String,
    tax_code: Option<String>,
    birth_date: Option<NaiveDate>,
    residence: Option<String>,
    kind: Option<String>,
    section: Option<String>,
    valid_from: NaiveDate,
    valid_to: Option<NaiveDate>,
    note: Option<String>,
    custom: Value,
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
