//! Entità giuridiche dell'ente, con forma e iscrizioni a registri.

use crate::http::Valid;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::structure::{
    Registration, Saved, db_error, numeric_tax_code_ok, optional, required, valid_code,
};
use crate::models::{self, LegalEntityPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LegalEntityInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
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
    /// Lo statuto ammette altri enti come soci (art. 35 c. 3 CTS); il limite non si controlla.
    #[serde(default)]
    pub admits_entity_members: bool,
    /// Come pagare (IBAN e causale, contanti in segreteria…), nel riepilogo dell'iscrizione.
    #[serde(default)]
    pub payment_instructions: Option<String>,
    /// Prefisso delle ricevute (lettere, cifre e trattino, al più 10, in maiuscolo): le ricevute
    /// nuove hanno una numerazione loro, «BSO-2026/0001»; vuoto = nessuno. Le emesse non cambiano.
    #[serde(default)]
    pub receipt_prefix: String,
    /// Prefisso delle fatture, come quello delle ricevute ma al più 8 caratteri; le note di credito
    /// elettroniche tengono la loro numerazione (NC).
    #[serde(default)]
    pub invoice_prefix: String,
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
    e.receipt_prefix = e.receipt_prefix.trim().to_uppercase();
    if !valid_prefix(&e.receipt_prefix, 10) {
        return Err(AppError::ReceiptPrefixInvalid);
    }
    e.invoice_prefix = e.invoice_prefix.trim().to_uppercase();
    if !valid_prefix(&e.invoice_prefix, 8) {
        return Err(AppError::InvoicePrefixInvalid);
    }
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

/// Vuoto, o da 1 a `max` fra lettere maiuscole, cifre e trattini, non all'inizio: come i vincoli
/// `legal_entity_receipt_prefix_check` e `legal_entity_invoice_prefix_check`.
fn valid_prefix(prefix: &str, max: usize) -> bool {
    prefix.len() <= max
        && !prefix.starts_with('-')
        && prefix
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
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
            since: r.since,
            until: r.until,
        })
        .await?;
    }
    Ok(())
}

/// Nuova entità giuridica. Permesso `structure.manage`.
#[utoipa::path(post, path = "/legal-entities", tag = "structure", request_body = LegalEntityInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `legal_entity.tax_code_invalid`, `legal_entity.vat_number_invalid`, `legal_entity.receipt_prefix_invalid`, `legal_entity.invoice_prefix_invalid`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: forma giuridica sconosciuta"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`: codice o codice fiscale già usati")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<LegalEntityInput>,
) -> laravel::Result<Created<Saved>> {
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
        admits_entity_members: e.admits_entity_members,
        payment_instructions: e.payment_instructions,
        receipt_prefix: e.receipt_prefix,
        invoice_prefix: e.invoice_prefix,
    })
    .await
    .map_err(db_error)?;
    save_registrations(&entity, &e.registrations).await?;
    let id = entity.id;
    events::emit("legal_entity.created", "legal_entity", id, json!({})).await?;
    Ok(Created(Saved { id }))
}

/// Modifica di un'entità giuridica. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}", tag = "structure", params(("legal_entity" = Uuid, Path)),
    request_body = LegalEntityInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "Come nella creazione"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update(
    current: CurrentAccount,
    mut entity: models::LegalEntity,
    Valid(input): Valid<LegalEntityInput>,
) -> laravel::Result<NoContent> {
    let e = validate_entity(input)?;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let id = entity.id;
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
        admits_entity_members: e.admits_entity_members,
        payment_instructions: e.payment_instructions,
        receipt_prefix: e.receipt_prefix,
        invoice_prefix: e.invoice_prefix,
    })
    .await
    .map_err(db_error)?;
    save_registrations(&entity, &e.registrations).await?;
    events::emit("legal_entity.updated", "legal_entity", id, json!({})).await?;
    Ok(NoContent)
}

/// Elimina un'entità che non ha ancora dati. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}", tag = "structure", params(("legal_entity" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`legal_entity.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    removals::refuse_if_linked(
        "payment_provider_account",
        "legal_entity_id",
        id,
        "legal_entity.in_use",
    )
    .await?;
    removals::remove("legal_entity", id, "legal_entity.in_use").await?;
    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    use super::valid_prefix;

    #[test]
    fn prefisso() {
        for ok in ["", "BSO", "A-1", "ABCDEFGHIJ"] {
            assert!(valid_prefix(ok, 10), "{ok}");
        }
        for ko in ["-A", "bso", "A B", "ABCDEFGHIJK", "À"] {
            assert!(!valid_prefix(ko, 10), "{ko}");
        }
    }
}
