//! Struttura dell'ente (piano F1): entità giuridiche con forma e iscrizioni a registri, tipi di
//! unità, unità organizzative e stagioni. Tutto si configura dal back-office, senza sviluppo.

use chrono::Datelike as _;
use laravel::http::Json;
use laravel::model::Relation as _;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::structure::LegalForm;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::seasons::{Season, all_seasons};
use crate::http::handlers::unit_types::UnitType;
use crate::http::handlers::units::{Unit, sections};
use crate::models::{self, LegalEntityPolicy};

pub(crate) fn valid_code(code: &str) -> Result<String, AppError> {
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

pub(crate) fn required(text: &str) -> Result<String, AppError> {
    let text = text.trim();
    if text.is_empty() {
        Err(AppError::NameRequired)
    } else {
        Ok(text.to_owned())
    }
}

pub(crate) fn optional(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Codice fiscale numerico di un ente o partita IVA: 11 cifre con cifra di controllo.
pub(crate) fn numeric_tax_code_ok(code: &str) -> bool {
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
pub(crate) fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// L'id di una riga nuova: la risposta delle creazioni di molte risorse.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

#[laravel::input]
#[derive(Serialize, utoipa::ToSchema)]
pub struct Registration {
    /// Registro, es. `sport_registry`, `runts`, `regional_music_schools`, `pa_recognition`.
    pub registry: String,
    pub number: String,
    #[schema(value_type = Option<NaiveDate>)]
    pub since: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub until: Option<laravel::time::civil::Date>,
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
    /// Lo statuto ammette altri enti come soci.
    pub admits_entity_members: bool,
    /// Come pagare, nel riepilogo che riceve chi si iscrive.
    pub payment_instructions: Option<String>,
    /// Prefisso delle ricevute; vuoto = nessuno.
    pub receipt_prefix: String,
    /// Il numero della prossima ricevuta dell'anno, col prefisso.
    pub next_receipt_number: String,
    /// Prefisso delle fatture; vuoto = nessuno.
    pub invoice_prefix: String,
    /// Il numero della prossima fattura dell'anno, col prefisso.
    pub next_invoice_number: String,
    /// Stripe: assente = non collegata, falso = onboarding da completare, vero = incassa.
    pub stripe_charges_enabled: Option<bool>,
    pub registrations: Vec<Registration>,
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
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<Structure>> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    let legal_forms = crate::actions::data::structure::legal_forms(locale).await?;
    let entities = models::LegalEntity::query()
        .with(
            models::LegalEntity::registrations
                .query(|r| r.order_by(models::LegalEntityRegistration::registry)),
        )
        .order_by(models::LegalEntity::name)
        .get()
        .await?;
    let stripe = crate::actions::data::structure::stripe_accounts().await?;
    let year = crate::tenancy::today().await?.year() as i16;
    let mut legal_entities = Vec::with_capacity(entities.len());
    for e in entities {
        let next =
            crate::actions::receipts::next_number(e.id, "receipt", &e.receipt_prefix, year).await?;
        let next_invoice =
            crate::actions::receipts::next_number(e.id, "invoice", &e.invoice_prefix, year).await?;
        legal_entities.push(LegalEntity {
            next_receipt_number: crate::actions::fiscal::label(&e.receipt_prefix, year, next),
            receipt_prefix: e.receipt_prefix,
            next_invoice_number: crate::actions::fiscal::label(
                &e.invoice_prefix,
                year,
                next_invoice,
            ),
            invoice_prefix: e.invoice_prefix,
            stripe_charges_enabled: stripe.iter().find(|(id, _)| *id == e.id).map(|s| s.1),
            registrations: e
                .registrations
                .iter()
                .map(|r| Registration {
                    registry: r.registry.clone(),
                    number: r.number.clone(),
                    since: r.since,
                    until: r.until,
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
            admits_entity_members: e.admits_entity_members,
            payment_instructions: e.payment_instructions,
        });
    }
    let unit_types = crate::actions::data::structure::unit_types(locale).await?;
    Ok(Json(Structure {
        legal_forms,
        legal_entities,
        unit_types,
        units: sections(locale, false).await?,
        seasons: all_seasons().await?,
    }))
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
