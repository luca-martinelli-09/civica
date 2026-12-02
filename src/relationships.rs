//! Rapporti con l'ente oltre al socio (staff, volontario, animatore), con i requisiti del tipo:
//! età minima e, sotto una certa età, l'autorizzazione di un tutore che può firmare.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::custom_fields::{self, PrivacyClass};
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::permissions::{PERSON_READ, PERSON_WRITE, STRUCTURE_MANAGE};
use crate::tabular::{Cell, Table};

const ENTITY: &str = "relationship";
const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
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
pub async fn types(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<RelationshipType>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "select id, code, {NAME} as name, min_age, guardian_consent_under, active
         from relationship_type order by not active, 3"
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(t): Json<RelationshipTypeInput>,
) -> Result<(StatusCode, Json<RelationshipSaved>), AppError> {
    let (code, name) = validate_type(&t)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into relationship_type (code, name_i18n, min_age, guardian_consent_under, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(t.min_age)
    .bind(t.guardian_consent_under)
    .bind(t.active)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(RelationshipSaved { id })))
}

/// Modifica un tipo di rapporto. Permesso `structure.manage`.
#[utoipa::path(put, path = "/relationship-types/{id}", tag = "persons", params(("id" = Uuid, Path)),
    request_body = RelationshipTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_type(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<RelationshipTypeInput>,
) -> Result<StatusCode, AppError> {
    let (code, name) = validate_type(&t)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let updated = sqlx::query(
        "update relationship_type set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                min_age = $5, guardian_consent_under = $6, active = $7
         where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(t.min_age)
    .bind(t.guardian_consent_under)
    .bind(t.active)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?
    .rows_affected();
    tx.commit().await?;
    if updated == 0 {
        Err(AppError::NotFound)
    } else {
        Ok(StatusCode::NO_CONTENT)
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
#[utoipa::path(get, path = "/persons/{id}/relationships", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<PersonRelationship>)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<PersonRelationship>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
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
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    let visible = custom_fields::visible_values(&mut tx, &current, ENTITY).await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(r): Json<NewRelationship>,
) -> Result<(StatusCode, Json<RelationshipSaved>), AppError> {
    let from = r.valid_from.unwrap_or_else(crate::tenancy::today_offline);
    if r.valid_to.is_some_and(|to| to < from) {
        return Err(AppError::DatesInvalid);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let (min_age, consent_under): (Option<i16>, Option<i16>) = sqlx::query_as(
        "select min_age, guardian_consent_under from relationship_type where id = $1 and active",
    )
    .bind(r.relationship_type_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let birth: Option<NaiveDate> = sqlx::query_scalar(
        "select birth_date from person where id = $1 and deleted_at is null and merged_into_person_id is null",
    )
    .bind(r.person_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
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
            let can_sign: bool = sqlx::query_scalar(
                "select exists (select 1 from guardianship where guardian_id = $1 and ward_id = $2
                                and valid_to is null and can_sign)",
            )
            .bind(guardian)
            .bind(r.person_id)
            .fetch_one(&mut *tx)
            .await?;
            if !can_sign {
                return Err(AppError::GuardianConsentRequired);
            }
            consent = Some(guardian);
        }
    }
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let custom = custom_fields::checked(&mut tx, &current, ENTITY, &r.custom).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into person_relationship (relationship_type_id, person_id, section_id, custom, valid_from,
                                          valid_to, guardian_consent_person_id, guardian_consent_at, note)
         values ($1, $2, $3, jsonb_strip_nulls($4), $5, $6, $7, case when $7::uuid is null then null else now() end, $8)
         returning id",
    )
    .bind(r.relationship_type_id)
    .bind(r.person_id)
    .bind(r.section_id)
    .bind(Value::Object(custom))
    .bind(from)
    .bind(r.valid_to)
    .bind(consent)
    .bind(note)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    events::emit(
        &mut tx,
        "relationship.opened",
        "person_relationship",
        id,
        json!({"person_id": r.person_id}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(RelationshipSaved { id })))
}

/// Cambia i campi personalizzati di un rapporto (`null` toglie un valore). Permesso `person.write`.
#[utoipa::path(put, path = "/person-relationships/{id}/custom", tag = "persons", params(("id" = Uuid, Path)),
    request_body = Object, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_custom(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(values): Json<Map<String, Value>>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let custom = custom_fields::checked(&mut tx, &current, ENTITY, &values).await?;
    let updated = sqlx::query(
        "update person_relationship set custom = jsonb_strip_nulls(custom || $2) where id = $1",
    )
    .bind(id)
    .bind(Value::Object(custom))
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Chiude oggi un rapporto in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relationships/{id}/end", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiuso"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let ended = sqlx::query(
        "update person_relationship set valid_to = greatest(current_date, valid_from)
         where id = $1 and (valid_to is null or valid_to > current_date)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if ended == 0 {
        return Err(AppError::NotFound);
    }
    events::emit(
        &mut tx,
        "relationship.ended",
        "person_relationship",
        id,
        json!({}),
    )
    .await?;
    tx.commit().await?;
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
    conn: &mut PgConnection,
    current: Option<&CurrentAccount>,
    locale: &str,
    f: &RelationshipFilter,
) -> Result<Table, AppError> {
    let all = custom_fields::defs_of(&mut *conn, locale, ENTITY).await?;
    let fields: Vec<custom_fields::FieldDef> = match current {
        Some(current) => custom_fields::readable(&mut *conn, current, all).await?,
        None => all
            .into_iter()
            .filter(|d| d.privacy_class == PrivacyClass::Common)
            .collect(),
    }
    .into_iter()
    .filter(|d| d.active && d.privacy_class != PrivacyClass::Special)
    .collect();
    let today = crate::tenancy::today(&mut *conn).await?;
    let rows: Vec<RelationshipRow> = sqlx::query_as(&format!(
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
    .bind(f.volunteer_engagements)
    .fetch_all(&mut *conn)
    .await?;
    let labels = crate::person_io::option_labels(&mut *conn, locale).await?;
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
