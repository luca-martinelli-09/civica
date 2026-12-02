//! Organizzazioni esterne e relazioni configurabili: una persona delegata al ritiro di un minore,
//! un familiare, il referente di un'azienda o di un Comune.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::model::{create, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, OrganizationPolicy};
use crate::permissions::{PERSON_READ, PERSON_WRITE, STRUCTURE_MANAGE};

const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

fn trim(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

// ───────────────────────── Organizzazioni ─────────────────────────

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Organization {
    #[serde(default)]
    pub id: Uuid,
    pub name: String,
    /// Comune, azienda, parrocchia, associazione…
    pub kind: Option<String>,
    pub tax_code: Option<String>,
    pub vat_number: Option<String>,
    /// Codice destinatario per la fattura elettronica.
    pub sdi_code: Option<String>,
    pub pec: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OrganizationQuery {
    pub q: Option<String>,
}

/// Organizzazioni dell'ente, cercate per nome o codice fiscale. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations", tag = "persons", params(OrganizationQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Organization>)))]
pub async fn organizations(
    current: CurrentAccount,
    Query(q): Query<OrganizationQuery>,
) -> Result<Json<Vec<Organization>>, AppError> {
    current.authorize(OrganizationPolicy::view_any, ()).await?;
    let mut found = models::Organization::query();
    for word in q.q.as_deref().unwrap_or_default().split_whitespace() {
        found = found.filter(
            models::Organization::name.contains(word)
                | models::Organization::tax_code.contains(word)
                | models::Organization::vat_number.contains(word),
        );
    }
    let rows = found
        .order_by(laravel::db::raw!("lower(name)").asc())
        .limit(200)
        .get()
        .await?;
    Ok(Json(rows.into_iter().map(Organization::from).collect()))
}

impl From<models::Organization> for Organization {
    fn from(o: models::Organization) -> Self {
        Self {
            id: o.id,
            name: o.name,
            kind: o.kind,
            tax_code: o.tax_code,
            vat_number: o.vat_number,
            sdi_code: o.sdi_code,
            pec: o.pec,
            email: o.email,
            phone: o.phone,
            address: o.address,
        }
    }
}

fn clean_org(mut o: Organization) -> Result<Organization, AppError> {
    o.name = o.name.trim().to_owned();
    if o.name.is_empty() {
        return Err(AppError::NameRequired);
    }
    o.kind = trim(o.kind);
    o.tax_code = trim(o.tax_code).map(|c| c.to_uppercase());
    o.vat_number = trim(o.vat_number);
    o.sdi_code = trim(o.sdi_code).map(|c| c.to_uppercase());
    o.pec = trim(o.pec);
    o.email = trim(o.email);
    o.phone = trim(o.phone);
    o.address = trim(o.address);
    Ok(o)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RelationSaved {
    pub id: Uuid,
}

/// Nuova organizzazione. Permesso `person.write`.
#[utoipa::path(post, path = "/organizations", tag = "persons", request_body = Organization,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved), (status = 400, body = ErrorBody, description = "`structure.name_required`")))]
pub async fn create_organization(
    current: CurrentAccount,
    Json(o): Json<Organization>,
) -> Result<(StatusCode, Json<RelationSaved>), AppError> {
    let o = clean_org(o)?;
    current.authorize(OrganizationPolicy::create, ()).await?;
    let id = create!(models::Organization {
        name: o.name,
        kind: o.kind,
        tax_code: o.tax_code,
        vat_number: o.vat_number,
        sdi_code: o.sdi_code,
        pec: o.pec,
        email: o.email,
        phone: o.phone,
        address: o.address,
    })
    .await?
    .id;
    Ok((StatusCode::CREATED, Json(RelationSaved { id })))
}

/// Modifica un'organizzazione. Permesso `person.write`.
#[utoipa::path(put, path = "/organizations/{id}", tag = "persons", params(("id" = Uuid, Path)),
    request_body = Organization, security(("session" = [])),
    responses((status = 204, description = "Salvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_organization(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(o): Json<Organization>,
) -> Result<StatusCode, AppError> {
    let o = clean_org(o)?;
    let mut organization = models::Organization::find_or_fail(id).await?;
    current
        .authorize(OrganizationPolicy::update, &organization)
        .await?;
    update!(organization {
        name: o.name,
        kind: o.kind,
        tax_code: o.tax_code,
        vat_number: o.vat_number,
        sdi_code: o.sdi_code,
        pec: o.pec,
        email: o.email,
        phone: o.phone,
        address: o.address,
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Tipi di relazione ─────────────────────────

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RelationType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// `person` o `organization`.
    pub target: String,
    pub requires_document: bool,
    pub active: bool,
}

/// Tipi di relazione dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/relation-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<RelationType>)))]
pub async fn relation_types(current: CurrentAccount) -> Result<Json<Vec<RelationType>>, AppError> {
    current.require(PERSON_READ).await?;
    let rows = crate::sql::query_built(&format!(
        "select id, code, {NAME} as name, target, requires_document, active from relation_type order by not active, 3"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Clone, Copy, Deserialize, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum RelationTarget {
    Person,
    Organization,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RelationTypeInput {
    pub code: String,
    pub name: String,
    pub target: RelationTarget,
    #[serde(default)]
    pub requires_document: bool,
    pub active: bool,
}

/// Nuovo tipo di relazione. Permesso `structure.manage`.
#[utoipa::path(post, path = "/relation-types", tag = "persons", request_body = RelationTypeInput,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_relation_type(
    current: CurrentAccount,
    Json(t): Json<RelationTypeInput>,
) -> Result<(StatusCode, Json<RelationSaved>), AppError> {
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
    current.require(STRUCTURE_MANAGE).await?;
    let id = crate::sql::query(
        "insert into relation_type (code, name_i18n, target, requires_document, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(t.target)
    .bind(t.requires_document)
    .bind(t.active)
    .scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    Ok((StatusCode::CREATED, Json(RelationSaved { id })))
}

// ───────────────────────── Relazioni della persona ─────────────────────────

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
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
    pub active: bool,
}

/// Relazioni di una persona, nei due versi. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/relations", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonRelation>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<PersonRelation>>, AppError> {
    current.require(PERSON_READ).await?;
    let rows = crate::sql::query_built(&format!(
        "select r.id, (select {NAME} from relation_type t where t.tenant_id = r.tenant_id and t.id = r.relation_type_id) as type_name,
                case when r.person_id = $2 then 'outgoing' else 'incoming' end as direction,
                case when r.person_id = $2 then r.related_person_id else r.person_id end as other_person_id,
                case when r.person_id = $2 then r.related_organization_id end as other_organization_id,
                coalesce((select o.name from organization o where o.tenant_id = r.tenant_id and o.id = r.related_organization_id and r.person_id = $2),
                         (select p.first_name || ' ' || p.last_name from person p where p.tenant_id = r.tenant_id
                            and p.id = case when r.person_id = $2 then r.related_person_id else r.person_id end)) as other_name,
                r.valid_from, r.valid_to, r.note, (r.valid_to is null or r.valid_to >= current_date) as active
         from person_relation r where r.person_id = $2 or r.related_person_id = $2
         order by 10 desc, r.valid_from desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(person).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewRelation {
    pub relation_type_id: Uuid,
    pub person_id: Uuid,
    /// Uno solo, secondo il destinatario del tipo.
    pub related_person_id: Option<Uuid>,
    pub related_organization_id: Option<Uuid>,
    pub valid_from: Option<NaiveDate>,
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
}

/// Nuova relazione. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relations", tag = "persons", request_body = NewRelation,
    security(("session" = [])),
    responses((status = 201, body = RelationSaved),
              (status = 400, body = ErrorBody, description = "`relation.target_mismatch`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn create(
    current: CurrentAccount,
    Json(r): Json<NewRelation>,
) -> Result<(StatusCode, Json<RelationSaved>), AppError> {
    let from = r.valid_from.unwrap_or_else(crate::tenancy::today_offline);
    if r.valid_to.is_some_and(|to| to < from) {
        return Err(AppError::DatesInvalid);
    }
    current.require(PERSON_WRITE).await?;
    let target: String =
        crate::sql::query("select target from relation_type where id = $1 and active")
            .bind(r.relation_type_id)
            .scalar_optional()
            .await?
            .ok_or(AppError::NotFound)?;
    let fits = match target.as_str() {
        "person" => r.related_person_id.is_some() && r.related_organization_id.is_none(),
        _ => r.related_organization_id.is_some() && r.related_person_id.is_none(),
    };
    if !fits || r.related_person_id == Some(r.person_id) {
        return Err(AppError::RelationTargetMismatch);
    }
    let note = r.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let id: Uuid = crate::sql::query(
        "insert into person_relation (relation_type_id, person_id, related_person_id, related_organization_id,
                                      valid_from, valid_to, note)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(r.relation_type_id)
    .bind(r.person_id)
    .bind(r.related_person_id)
    .bind(r.related_organization_id)
    .bind(from)
    .bind(r.valid_to)
    .bind(note).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    events::emit(
        "relation.created",
        "person_relation",
        id,
        json!({"person_id": r.person_id}),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(RelationSaved { id })))
}

/// Chiude oggi una relazione in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/person-relations/{id}/end", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Chiusa"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.require(PERSON_WRITE).await?;
    let ended = crate::sql::query(
        "update person_relation set valid_to = greatest(current_date, valid_from)
         where id = $1 and (valid_to is null or valid_to > current_date)",
    )
    .bind(id)
    .exec()
    .await?;
    if ended == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
