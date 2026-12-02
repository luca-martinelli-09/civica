//! Struttura dell'ente (piano F1): entità giuridiche con forma e iscrizioni a registri, tipi di
//! unità, unità organizzative e stagioni. Tutto si configura dal back-office, senza sviluppo.

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::{Relation as _, create, update as save};
use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, LegalEntityPolicy, SeasonPolicy, SectionPolicy};
use crate::support::time::{from_naive, to_naive};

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
fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

// ───────────────────────── Lettura ─────────────────────────

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct LegalForm {
    pub code: String,
    pub name: String,
    pub has_members: bool,
    pub can_be_ets: bool,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct Registration {
    /// Registro, es. `sport_registry`, `runts`, `regional_music_schools`, `pa_recognition`.
    pub registry: String,
    pub number: String,
    pub since: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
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
    pub registrations: Vec<Registration>,
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct UnitType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Unit {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub legal_entity_id: Uuid,
    pub unit_type_id: Option<Uuid>,
    pub active: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Season {
    pub id: Uuid,
    pub code: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `draft`, `open`, `closed`.
    pub status: String,
}

impl From<models::Season> for Season {
    fn from(s: models::Season) -> Self {
        Self {
            id: s.id,
            code: s.code,
            starts_on: to_naive(s.starts_on),
            ends_on: to_naive(s.ends_on),
            status: s.status.code().to_owned(),
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Structure {
    pub legal_forms: Vec<LegalForm>,
    pub legal_entities: Vec<LegalEntity>,
    pub unit_types: Vec<UnitType>,
    pub units: Vec<Unit>,
    pub seasons: Vec<Season>,
}

/// Le stagioni dalla più recente.
async fn all_seasons() -> Result<Vec<Season>, AppError> {
    let seasons = models::Season::query()
        .order_by(models::Season::starts_on.desc())
        .get()
        .await?;
    Ok(seasons.into_iter().map(Season::from).collect())
}

/// Le unità (tutte o solo le attive), per nome nella lingua dell'ente.
async fn sections(locale: &str, only_active: bool) -> Result<Vec<Unit>, AppError> {
    Ok(db::table("section")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["legal_entity_id", "unit_type_id", "active"])
        .when(only_active, |q| q.filter(col("active").eq(true)))
        .order_by(db::raw!("not active"))
        .order_by("name")
        .get()
        .await?)
}

/// Tutta la struttura dell'ente, per la pagina Organizzazione. Permesso `structure.manage`.
#[utoipa::path(get, path = "/structure", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Structure), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn get(current: CurrentAccount) -> Result<Json<Structure>, AppError> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    let legal_forms = db::table("platform.legal_form")
        .select(["code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["has_members", "can_be_ets"])
        .order_by(db::raw!("code = 'other'"))
        .order_by("name")
        .get()
        .await?;
    let entities = models::LegalEntity::query()
        .with(
            models::LegalEntity::registrations
                .query(|r| r.order_by(models::LegalEntityRegistration::registry)),
        )
        .order_by(models::LegalEntity::name)
        .get()
        .await?;
    // platform.stripe_account non ha la RLS: il join con legal_entity tiene solo l'ente
    let stripe: Vec<(Uuid, bool)> = db::table("platform.stripe_account as s")
        .join(
            "legal_entity as e",
            col("e.tenant_id").eq(col("s.tenant_id")) & col("e.id").eq(col("s.legal_entity_id")),
        )
        .select(["s.legal_entity_id", "s.charges_enabled"])
        .get()
        .await?;
    let legal_entities = entities
        .into_iter()
        .map(|e| LegalEntity {
            stripe_charges_enabled: stripe.iter().find(|(id, _)| *id == e.id).map(|s| s.1),
            registrations: e
                .registrations
                .iter()
                .map(|r| Registration {
                    registry: r.registry.clone(),
                    number: r.number.clone(),
                    since: r.since.map(to_naive),
                    until: r.until.map(to_naive),
                })
                .collect(),
            id: e.id,
            code: e.code,
            name: e.name,
            legal_form: e.legal_form,
            ets_branch: e.ets_branch,
            tax_code: e.tax_code,
            vat_number: e.vat_number,
            address: e.address,
            fiscal_year_start_month: e.fiscal_year_start_month,
            stamp_duty: e.stamp_duty,
            stamp_duty_text: e.stamp_duty_text,
            credit_validity_months: e.credit_validity_months,
            sepa_iban: e.sepa_iban,
            payment_instructions: e.payment_instructions,
        })
        .collect();
    let unit_types = db::table("unit_type")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .order_by("name")
        .get()
        .await?;
    Ok(Json(Structure {
        legal_forms,
        legal_entities,
        unit_types,
        units: sections(locale, false).await?,
        seasons: all_seasons().await?,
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
    entity: &models::LegalEntity,
    registrations: &[Registration],
) -> Result<(), AppError> {
    entity.registrations().delete().await?;
    for r in registrations {
        create!(entity.registrations() {
            registry: &r.registry,
            number: &r.number,
            since: r.since.map(from_naive),
            until: r.until.map(from_naive),
        })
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
    current: CurrentAccount,
    Json(input): Json<LegalEntityInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let e = validate_entity(input)?;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let entity = create!(models::LegalEntity {
        code: e.code,
        name: e.name,
        legal_form: e.legal_form,
        ets_branch: e.ets_branch,
        tax_code: e.tax_code,
        vat_number: e.vat_number,
        address: e.address,
        fiscal_year_start_month: e.fiscal_year_start_month,
        stamp_duty: e.stamp_duty,
        stamp_duty_text: e.stamp_duty_text,
        credit_validity_months: e.credit_validity_months,
        sepa_iban: e.sepa_iban,
        payment_instructions: e.payment_instructions,
    })
    .await
    .map_err(db_error)?;
    save_registrations(&entity, &e.registrations).await?;
    let id = entity.id;
    events::emit("legal_entity.created", "legal_entity", id, json!({})).await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica di un'entità giuridica. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}", tag = "structure", params(("legal_entity" = Uuid, Path)),
    request_body = LegalEntityInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "Come nella creazione"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update_entity(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<LegalEntityInput>,
) -> Result<StatusCode, AppError> {
    let e = validate_entity(input)?;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let mut entity = models::LegalEntity::find_or_fail(id).await?;
    save!(entity {
        code: e.code,
        name: e.name,
        legal_form: e.legal_form,
        ets_branch: e.ets_branch,
        tax_code: e.tax_code,
        vat_number: e.vat_number,
        address: e.address,
        fiscal_year_start_month: e.fiscal_year_start_month,
        stamp_duty: e.stamp_duty,
        stamp_duty_text: e.stamp_duty_text,
        credit_validity_months: e.credit_validity_months,
        sepa_iban: e.sepa_iban,
        payment_instructions: e.payment_instructions,
    })
    .await
    .map_err(db_error)?;
    save_registrations(&entity, &e.registrations).await?;
    events::emit("legal_entity.updated", "legal_entity", id, json!({})).await?;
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
    current: CurrentAccount,
    Json(input): Json<UnitTypeInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let id = create!(models::UnitType {
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): name }),
    })
    .await
    .map_err(db_error)?
    .id;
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
pub async fn units(current: CurrentAccount) -> Result<Json<Vec<Unit>>, AppError> {
    current.authorize(SectionPolicy::view_any, ()).await?;
    let rows = sections(&current.tenant.default_locale, true).await?;
    Ok(Json(rows))
}

/// Stagioni dell'ente, dalla più recente, per scegliere dove sta un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/seasons", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Season>)))]
pub async fn seasons(current: CurrentAccount) -> Result<Json<Vec<Season>>, AppError> {
    current.authorize(SeasonPolicy::view_any, ()).await?;
    let rows = all_seasons().await?;
    Ok(Json(rows))
}

#[utoipa::path(post, path = "/units", tag = "structure", request_body = UnitInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`: entità o tipo inesistenti"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_unit(
    current: CurrentAccount,
    Json(input): Json<UnitInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    current.authorize(SectionPolicy::manage, ()).await?;
    let id = create!(models::Section {
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): name }),
        legal_entity_id: input.legal_entity_id,
        unit_type_id: input.unit_type_id,
        active: input.active,
    })
    .await
    .map_err(db_error)?
    .id;
    events::emit("unit.created", "section", id, json!({})).await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica di un'unità (anche disattivarla). Permesso `structure.manage`.
#[utoipa::path(put, path = "/units/{unit}", tag = "structure", params(("unit" = Uuid, Path)),
    request_body = UnitInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update_unit(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<UnitInput>,
) -> Result<StatusCode, AppError> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    current.authorize(SectionPolicy::manage, ()).await?;
    let mut unit = models::Section::find_or_fail(id).await?;
    let mut name_i18n = unit.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), name.into());
    }
    save!(unit {
        code,
        name_i18n,
        legal_entity_id: input.legal_entity_id,
        unit_type_id: input.unit_type_id,
        active: input.active,
    })
    .await
    .map_err(db_error)?;
    events::emit("unit.updated", "section", id, json!({})).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Stagioni ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeasonStatus {
    Draft,
    Open,
    Closed,
}

impl SeasonStatus {
    pub fn code(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }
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
    current: CurrentAccount,
    Json(input): Json<SeasonInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let code = validate_season(&input)?;
    current.authorize(SeasonPolicy::manage, ()).await?;
    let id = create!(models::Season {
        code,
        starts_on: from_naive(input.starts_on),
        ends_on: from_naive(input.ends_on),
        status: input.status,
    })
    .await
    .map_err(db_error)?
    .id;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica di una stagione (anche apertura e chiusura). Permesso `structure.manage`.
#[utoipa::path(put, path = "/seasons/{season}", tag = "structure", params(("season" = Uuid, Path)),
    request_body = SeasonInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update_season(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<SeasonInput>,
) -> Result<StatusCode, AppError> {
    let code = validate_season(&input)?;
    current.authorize(SeasonPolicy::manage, ()).await?;
    let mut season = models::Season::find_or_fail(id).await?;
    save!(season {
        code,
        starts_on: from_naive(input.starts_on),
        ends_on: from_naive(input.ends_on),
        status: input.status,
    })
    .await
    .map_err(db_error)?;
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
