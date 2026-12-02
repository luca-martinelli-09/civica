//! Struttura dell'ente (piano F1): entità giuridiche con forma e iscrizioni a registri, tipi di
//! unità, unità organizzative e stagioni. Tutto si configura dal back-office, senza sviluppo.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::permissions::STRUCTURE_MANAGE;

/// Nome tradotto nella lingua dell'ente, poi italiano, poi il primo disponibile.
const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

fn valid_code(code: &str) -> Result<String, AppError> {
    let code = code.trim().to_lowercase();
    let mut chars = code.chars();
    let ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(code)
    } else {
        Err(AppError::CodeInvalid)
    }
}

fn required(text: &str) -> Result<String, AppError> {
    let text = text.trim();
    if text.is_empty() {
        Err(AppError::NameRequired)
    } else {
        Ok(text.to_owned())
    }
}

fn optional(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Codice fiscale numerico di un ente o partita IVA: 11 cifre con cifra di controllo.
fn numeric_tax_code_ok(code: &str) -> bool {
    let digits: Vec<u32> = code.chars().filter_map(|c| c.to_digit(10)).collect();
    if code.len() != 11 || digits.len() != 11 {
        return false;
    }
    let sum: u32 = digits[..10]
        .iter()
        .enumerate()
        .map(|(i, &d)| {
            if i % 2 == 0 {
                d
            } else {
                let x = d * 2;
                if x > 9 { x - 9 } else { x }
            }
        })
        .sum();
    (10 - sum % 10) % 10 == digits[10]
}

/// Errori del database che dipendono dai dati dell'utente.
fn db_error(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

// ───────────────────────── Lettura ─────────────────────────

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct LegalForm {
    pub code: String,
    pub name: String,
    pub has_members: bool,
    pub can_be_ets: bool,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Registration {
    /// Registro, es. `sport_registry`, `runts`, `regional_music_schools`, `pa_recognition`.
    pub registry: String,
    pub number: String,
    pub since: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct LegalEntity {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub legal_form: String,
    pub ets_branch: bool,
    pub tax_code: String,
    pub vat_number: Option<String>,
    pub address: Option<String>,
    pub fiscal_year_start_month: i16,
    /// Imposta di bollo sulle ricevute: `exempt`, `virtual` o `physical`.
    pub stamp_duty: String,
    /// Dicitura sulla ricevuta: l'esenzione con la norma o gli estremi del bollo virtuale.
    pub stamp_duty_text: Option<String>,
    /// Mesi di validità del credito; assente = non scade.
    pub credit_validity_months: Option<i16>,
    /// IBAN dell'entità, da cui partono i bonifici ai collaboratori.
    pub sepa_iban: Option<String>,
    /// Come pagare, nel riepilogo che riceve chi si iscrive.
    pub payment_instructions: Option<String>,
    /// Stripe: assente = non collegata, falso = onboarding da completare, vero = incassa.
    pub stripe_charges_enabled: Option<bool>,
    #[sqlx(json)]
    pub registrations: Vec<Registration>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct UnitType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Unit {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub legal_entity_id: Uuid,
    pub unit_type_id: Option<Uuid>,
    pub active: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Season {
    pub id: Uuid,
    pub code: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `draft`, `open`, `closed`.
    pub status: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Structure {
    pub legal_forms: Vec<LegalForm>,
    pub legal_entities: Vec<LegalEntity>,
    pub unit_types: Vec<UnitType>,
    pub units: Vec<Unit>,
    pub seasons: Vec<Season>,
}

/// Tutta la struttura dell'ente, per la pagina Organizzazione. Permesso `structure.manage`.
#[utoipa::path(get, path = "/structure", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Structure), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Structure>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let locale = &current.tenant.default_locale;
    let legal_forms = sqlx::query_as(&format!(
        "select code, {NAME} as name, has_members, can_be_ets from platform.legal_form order by code = 'other', 2"
    ))
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    let legal_entities = sqlx::query_as(
        "select e.id, e.code, e.name, e.legal_form, e.ets_branch, e.tax_code, e.vat_number, e.address,
                e.fiscal_year_start_month, e.stamp_duty, e.stamp_duty_text, e.credit_validity_months,
                e.sepa_iban, e.payment_instructions,
                (select s.charges_enabled from platform.stripe_account s
                 where s.tenant_id = e.tenant_id and s.legal_entity_id = e.id) as stripe_charges_enabled,
                coalesce((select jsonb_agg(jsonb_build_object('registry', r.registry, 'number', r.number,
                                                              'since', r.since, 'until', r.until)
                                           order by r.registry)
                          from legal_entity_registration r
                          where r.tenant_id = e.tenant_id and r.legal_entity_id = e.id), '[]') as registrations
         from legal_entity e order by e.name",
    )
    .fetch_all(&mut *tx)
    .await?;
    let unit_types = sqlx::query_as(&format!(
        "select id, code, {NAME} as name from unit_type order by 3"
    ))
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    let units = sqlx::query_as(&format!(
        "select id, code, {NAME} as name, legal_entity_id, unit_type_id, active from section
         order by not active, 3"
    ))
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    let seasons = sqlx::query_as(
        "select id, code, starts_on, ends_on, status from season order by starts_on desc",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Structure {
        legal_forms,
        legal_entities,
        unit_types,
        units,
        seasons,
    }))
}

// ───────────────────────── Entità giuridiche ─────────────────────────

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LegalEntityInput {
    pub code: String,
    pub name: String,
    /// Codice di `legal_forms`.
    pub legal_form: String,
    #[serde(default)]
    pub ets_branch: bool,
    /// Codice fiscale numerico dell'ente (11 cifre).
    pub tax_code: String,
    pub vat_number: Option<String>,
    pub address: Option<String>,
    pub fiscal_year_start_month: i16,
    /// Imposta di bollo sulle ricevute oltre 77,47 €: `exempt` (predefinito), `virtual` (serve la
    /// dicitura con l'autorizzazione) o `physical`.
    #[serde(default = "exempt")]
    pub stamp_duty: String,
    pub stamp_duty_text: Option<String>,
    /// Mesi di validità del credito; assente = non scade.
    #[serde(default)]
    pub credit_validity_months: Option<i16>,
    #[serde(default)]
    pub sepa_iban: Option<String>,
    /// Come pagare (IBAN e causale, contanti in segreteria…), nel riepilogo dell'iscrizione.
    #[serde(default)]
    pub payment_instructions: Option<String>,
    /// Sostituiscono quelle salvate.
    #[serde(default)]
    pub registrations: Vec<Registration>,
}

fn exempt() -> String {
    "exempt".into()
}

fn validate_entity(mut e: LegalEntityInput) -> Result<LegalEntityInput, AppError> {
    e.code = valid_code(&e.code)?;
    e.name = required(&e.name)?;
    e.tax_code = e.tax_code.trim().to_owned();
    if !numeric_tax_code_ok(&e.tax_code) {
        return Err(AppError::EntityTaxCodeInvalid);
    }
    e.vat_number = optional(e.vat_number);
    e.sepa_iban = match optional(e.sepa_iban) {
        Some(text) => Some(
            crate::bank_files::iban(&text)
                .ok_or(AppError::PaymentInvalid("IBAN dell'entità".into()))?,
        ),
        None => None,
    };
    if e.vat_number
        .as_deref()
        .is_some_and(|v| !numeric_tax_code_ok(v))
    {
        return Err(AppError::VatNumberInvalid);
    }
    e.address = optional(e.address);
    e.stamp_duty_text = optional(e.stamp_duty_text);
    e.payment_instructions = optional(e.payment_instructions);
    if e.payment_instructions
        .as_deref()
        .is_some_and(|t| t.chars().count() > 2000)
    {
        return Err(AppError::PaymentInvalid(
            "come pagare: al massimo 2000 caratteri".into(),
        ));
    }
    let stamp_ok = match e.stamp_duty.as_str() {
        "virtual" => e.stamp_duty_text.is_some(),
        "exempt" | "physical" => true,
        _ => false,
    };
    if !stamp_ok || !(1..=12).contains(&e.fiscal_year_start_month) {
        return Err(AppError::DatesInvalid);
    }
    for r in &mut e.registrations {
        r.registry = valid_code(&r.registry)?.replace('-', "_");
        r.number = required(&r.number)?;
        if r.since.zip(r.until).is_some_and(|(s, u)| u < s) {
            return Err(AppError::DatesInvalid);
        }
    }
    Ok(e)
}

async fn save_registrations(
    conn: &mut PgConnection,
    entity: Uuid,
    registrations: &[Registration],
) -> Result<(), AppError> {
    sqlx::query("delete from legal_entity_registration where legal_entity_id = $1")
        .bind(entity)
        .execute(&mut *conn)
        .await?;
    for r in registrations {
        sqlx::query(
            "insert into legal_entity_registration (legal_entity_id, registry, number, since, until)
             values ($1, $2, $3, $4, $5)",
        )
        .bind(entity)
        .bind(&r.registry)
        .bind(&r.number)
        .bind(r.since)
        .bind(r.until)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

/// Nuova entità giuridica. Permesso `structure.manage`.
#[utoipa::path(post, path = "/legal-entities", tag = "structure", request_body = LegalEntityInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `legal_entity.tax_code_invalid`, `legal_entity.vat_number_invalid`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: forma giuridica sconosciuta"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`: codice o codice fiscale già usati")))]
pub async fn create_entity(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(input): Json<LegalEntityInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let e = validate_entity(input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into legal_entity (code, name, legal_form, ets_branch, tax_code, vat_number, address,
                                   fiscal_year_start_month, stamp_duty, stamp_duty_text, credit_validity_months,
                                   sepa_iban, payment_instructions)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) returning id",
    )
    .bind(&e.code)
    .bind(&e.name)
    .bind(&e.legal_form)
    .bind(e.ets_branch)
    .bind(&e.tax_code)
    .bind(&e.vat_number)
    .bind(&e.address)
    .bind(e.fiscal_year_start_month)
    .bind(&e.stamp_duty)
    .bind(&e.stamp_duty_text)
    .bind(e.credit_validity_months)
    .bind(&e.sepa_iban)
    .bind(&e.payment_instructions)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    save_registrations(&mut tx, id, &e.registrations).await?;
    events::emit(
        &mut tx,
        "legal_entity.created",
        "legal_entity",
        id,
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica di un'entità giuridica. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{id}", tag = "structure", params(("id" = Uuid, Path)),
    request_body = LegalEntityInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "Come nella creazione"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update_entity(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<LegalEntityInput>,
) -> Result<StatusCode, AppError> {
    let e = validate_entity(input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let updated = sqlx::query(
        "update legal_entity set code = $2, name = $3, legal_form = $4, ets_branch = $5, tax_code = $6,
                vat_number = $7, address = $8, fiscal_year_start_month = $9, stamp_duty = $10,
                stamp_duty_text = $11, credit_validity_months = $12,
                sepa_iban = $13, payment_instructions = $14
         where id = $1",
    )
    .bind(id)
    .bind(&e.code)
    .bind(&e.name)
    .bind(&e.legal_form)
    .bind(e.ets_branch)
    .bind(&e.tax_code)
    .bind(&e.vat_number)
    .bind(&e.address)
    .bind(e.fiscal_year_start_month)
    .bind(&e.stamp_duty)
    .bind(&e.stamp_duty_text)
    .bind(e.credit_validity_months)
    .bind(&e.sepa_iban)
    .bind(&e.payment_instructions)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    save_registrations(&mut tx, id, &e.registrations).await?;
    events::emit(
        &mut tx,
        "legal_entity.updated",
        "legal_entity",
        id,
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Tipi di unità e unità ─────────────────────────

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UnitTypeInput {
    pub code: String,
    /// Nella lingua dell'ente.
    pub name: String,
}

/// Nuovo tipo di unità. Permesso `structure.manage`.
#[utoipa::path(post, path = "/unit-types", tag = "structure", request_body = UnitTypeInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_unit_type(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(input): Json<UnitTypeInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into unit_type (code, name_i18n) values ($1, jsonb_build_object($2::text, $3::text)) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UnitInput {
    pub code: String,
    /// Nella lingua dell'ente; le altre traduzioni restano.
    pub name: String,
    pub legal_entity_id: Uuid,
    pub unit_type_id: Option<Uuid>,
    pub active: bool,
}

/// Nuova unità organizzativa (sezione, scuola, gruppo). Permesso `structure.manage`.
/// Unità attive dell'ente, per scegliere dove sta un'offerta o un gruppo. Permesso `person.read`.
#[utoipa::path(get, path = "/units", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Unit>)))]
pub async fn units(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Unit>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current
        .require(&mut tx, crate::permissions::PERSON_READ)
        .await?;
    let rows = sqlx::query_as(&format!(
        "select id, code, {NAME} as name, legal_entity_id, unit_type_id, active from section where active order by 3"
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Stagioni dell'ente, dalla più recente, per scegliere dove sta un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/seasons", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Season>)))]
pub async fn seasons(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Season>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current
        .require(&mut tx, crate::permissions::PERSON_READ)
        .await?;
    let rows = sqlx::query_as(
        "select id, code, starts_on, ends_on, status from season order by starts_on desc",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[utoipa::path(post, path = "/units", tag = "structure", request_body = UnitInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`: entità o tipo inesistenti"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_unit(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(input): Json<UnitInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into section (code, name_i18n, legal_entity_id, unit_type_id, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(input.legal_entity_id)
    .bind(input.unit_type_id)
    .bind(input.active)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    events::emit(&mut tx, "unit.created", "section", id, json!({})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica di un'unità (anche disattivarla). Permesso `structure.manage`.
#[utoipa::path(put, path = "/units/{id}", tag = "structure", params(("id" = Uuid, Path)),
    request_body = UnitInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update_unit(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<UnitInput>,
) -> Result<StatusCode, AppError> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let updated = sqlx::query(
        "update section set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                legal_entity_id = $5, unit_type_id = $6, active = $7
         where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(input.legal_entity_id)
    .bind(input.unit_type_id)
    .bind(input.active)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    events::emit(&mut tx, "unit.updated", "section", id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Stagioni ─────────────────────────

#[derive(Clone, Copy, Deserialize, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum SeasonStatus {
    Draft,
    Open,
    Closed,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SeasonInput {
    /// Es. `2026/27`.
    pub code: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    pub status: SeasonStatus,
}

fn validate_season(s: &SeasonInput) -> Result<String, AppError> {
    let code = s.code.trim();
    if code.is_empty() {
        return Err(AppError::NameRequired);
    }
    if s.ends_on <= s.starts_on {
        return Err(AppError::DatesInvalid);
    }
    Ok(code.to_owned())
}

/// Nuova stagione. Permesso `structure.manage`.
#[utoipa::path(post, path = "/seasons", tag = "structure", request_body = SeasonInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.name_required`, `structure.dates_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_season(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(input): Json<SeasonInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let code = validate_season(&input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into season (code, starts_on, ends_on, status) values ($1, $2, $3, $4) returning id",
    )
    .bind(code)
    .bind(input.starts_on)
    .bind(input.ends_on)
    .bind(input.status)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica di una stagione (anche apertura e chiusura). Permesso `structure.manage`.
#[utoipa::path(put, path = "/seasons/{id}", tag = "structure", params(("id" = Uuid, Path)),
    request_body = SeasonInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update_season(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<SeasonInput>,
) -> Result<StatusCode, AppError> {
    let code = validate_season(&input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let updated = sqlx::query(
        "update season set code = $2, starts_on = $3, ends_on = $4, status = $5 where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(input.starts_on)
    .bind(input.ends_on)
    .bind(input.status)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codici_fiscali_numerici() {
        assert!(numeric_tax_code_ok("00743110157")); // partita IVA di esempio valida
        assert!(!numeric_tax_code_ok("00743110158"));
        assert!(!numeric_tax_code_ok("0074311015"));
        assert!(!numeric_tax_code_ok("0074311015A"));
    }

    #[test]
    fn codici_stabili() {
        assert_eq!(valid_code(" Calcio-1 ").unwrap(), "calcio-1");
        assert!(valid_code("-calcio").is_err());
        assert!(valid_code("scuola musica").is_err());
        assert!(valid_code("").is_err());
    }
}
