//! Le persone dell'ente fuori dalle richieste: controlli e normalizzazione della scheda, inserimento
//! e sovrascrittura (famiglie, import, fusione), filtri e ordinamenti dell'elenco.

use chrono::NaiveDate;
use laravel::db;
use laravel::model::{create, update};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{self, Sex};
use crate::support::time::{from_naive, to_naive};
use crate::tax_code;

// Chi può scriverla lo decide `PersonPolicy`; il resto dei controlli è in `validate`.
/// Dati della scheda, uguali in creazione e modifica. Testi vuoti = campo vuoto.
#[laravel::input]
#[validate(anyone)]
#[derive(Clone, Default, serde::Serialize, utoipa::ToSchema)]
pub struct PersonInput {
    #[validate(required.message("person.name_required"))]
    pub first_name: String,
    #[validate(required.message("person.name_required"))]
    pub last_name: String,
    #[schema(value_type = Option<NaiveDate>)]
    pub birth_date: Option<laravel::time::civil::Date>,
    /// Solo ai fini del codice fiscale.
    pub sex: Option<Sex>,
    /// Facoltativo (persone straniere). Se c'è, data di nascita e sesso mancanti si leggono da qui.
    pub tax_code: Option<String>,
    pub birth_place: Option<String>,
    /// Codici ISO 3166 a due lettere.
    pub birth_country: Option<String>,
    pub citizenship: Option<String>,
    pub email: Option<String>,
    /// Con o senza prefisso internazionale: senza, si intende italiano.
    pub phone: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    pub country: Option<String>,
    pub preferred_locale: Option<String>,
    /// Campi aggiuntivi da scrivere insieme alla scheda, come in `PUT /persons/{person}/custom`:
    /// solo quelli da cambiare, `null` toglie il valore. Assente = non si toccano.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub custom: Option<serde_json::Map<String, serde_json::Value>>,
}

/// Caratteri al massimo di un tag.
pub const MAX_TAG: usize = 40;
/// Tag al massimo di una persona.
pub const MAX_TAGS: usize = 50;

/// Un tag pulito: spazi ripetuti tolti, da 1 a `MAX_TAG` caratteri.
pub fn clean_tag(tag: &str) -> Result<String, AppError> {
    let tag = tag.split_whitespace().collect::<Vec<_>>().join(" ");
    if tag.is_empty() || tag.chars().count() > MAX_TAG {
        return Err(AppError::PersonTagInvalid);
    }
    Ok(tag)
}

/// I tag puliti, senza doppioni (senza badare alle maiuscole: resta il primo), in ordine.
pub fn clean_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Result<Vec<String>, AppError> {
    let mut out: Vec<String> = vec![];
    for (n, t) in tags.into_iter().enumerate() {
        if n >= MAX_TAGS {
            return Err(AppError::PersonTagInvalid);
        }
        let t = clean_tag(t)?;
        if !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out.sort_by_key(|t| t.to_lowercase());
    Ok(out)
}

/// Filtro dell'elenco: `$1` sono le parole cercate (`search_words`). Lo usa anche l'esportazione.
pub(crate) const LIST_FILTER: &str =
    "archived_at is null and deleted_at is null and merged_into_person_id is null and not exists (
    select 1 from unnest($1::text[]) w
    where not (first_name ilike w or last_name ilike w or coalesce(tax_code, '') ilike w
               or coalesce(email, '') ilike w or coalesce(phone, '') ilike w))";

/// Il testo dell'utente dentro un `like`: i caratteri jolly valgono come testo.
pub(crate) fn like_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Ogni parola deve comparire in uno dei campi: "rossi anna" trova Anna Rossi. I caratteri
/// jolly dell'utente valgono come testo.
pub(crate) fn search_words(q: Option<&str>) -> Vec<String> {
    q.unwrap_or_default()
        .split_whitespace()
        .map(|w| format!("%{}%", like_escape(w)))
        .collect()
}

/// Colonne ordinabili: solo da questo elenco, mai testo dell'utente nella query.
pub(crate) fn order_by(sort: Option<&str>) -> &'static str {
    match sort.unwrap_or("last_name") {
        "first_name" => "lower(first_name), lower(last_name)",
        "-first_name" => "lower(first_name) desc, lower(last_name) desc",
        "birth_date" => "birth_date nulls last, lower(last_name)",
        "-birth_date" => "birth_date desc nulls last, lower(last_name)",
        "city" => "lower(city) nulls last, lower(last_name)",
        "-city" => "lower(city) desc nulls last, lower(last_name)",
        "-last_name" => "lower(last_name) desc, lower(first_name) desc",
        _ => "lower(last_name), lower(first_name)",
    }
}

fn clean(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// Numero in formato internazionale E.164; senza prefisso si intende italiano.
pub(crate) fn normalize_phone(raw: &str) -> Option<String> {
    let mut phone: String = raw
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '.' | '/' | '(' | ')'))
        .collect();
    if let Some(rest) = phone.strip_prefix("00") {
        phone = format!("+{rest}");
    }
    if !phone.starts_with('+') {
        phone = format!("+39{phone}");
    }
    let digits = &phone[1..];
    let ok = (7..=15).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
        && !digits.starts_with('0');
    ok.then_some(phone)
}

pub(crate) fn valid_email(email: &str) -> bool {
    match email.split_once('@') {
        Some((user, domain)) => {
            !user.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !email.chars().any(char::is_whitespace)
                && !domain.contains('@')
        }
        None => false,
    }
}

pub(crate) fn country(value: Option<String>) -> Result<Option<String>, AppError> {
    match clean(value).map(|c| c.to_uppercase()) {
        Some(c) if c.len() == 2 && c.chars().all(|ch| ch.is_ascii_uppercase()) => Ok(Some(c)),
        Some(_) => Err(AppError::CountryInvalid),
        None => Ok(None),
    }
}

/// Il più lungo dei testi della scheda.
const MAX_TEXT: usize = 254;

/// Controlli e normalizzazione prima di salvare: è il confine con l'esterno.
pub(crate) fn validate(mut input: PersonInput, today: NaiveDate) -> Result<PersonInput, AppError> {
    input.first_name = input.first_name.trim().to_owned();
    input.last_name = input.last_name.trim().to_owned();
    if input.first_name.is_empty() || input.last_name.is_empty() {
        return Err(AppError::PersonNameRequired);
    }
    let texts = [
        Some(&input.first_name),
        Some(&input.last_name),
        input.email.as_ref(),
        input.birth_place.as_ref(),
        input.street.as_ref(),
        input.postal_code.as_ref(),
        input.city.as_ref(),
        input.province.as_ref(),
        input.preferred_locale.as_ref(),
    ];
    if texts
        .into_iter()
        .flatten()
        .any(|t| t.chars().count() > MAX_TEXT)
    {
        return Err(AppError::RequestInvalid(format!(
            "un dato supera i {MAX_TEXT} caratteri"
        )));
    }
    input.tax_code = clean(input.tax_code).map(|c| tax_code::normalize(&c));
    if let Some(code) = &input.tax_code {
        let decoded = tax_code::decode(code, today).ok_or(AppError::TaxCodeInvalid)?;
        let sex = if decoded.sex == "F" { Sex::F } else { Sex::M };
        if input
            .birth_date
            .is_some_and(|d| to_naive(d) != decoded.birth_date)
            || input.sex.is_some_and(|s| s != sex)
        {
            return Err(AppError::TaxCodeMismatch);
        }
        input.birth_date = Some(from_naive(decoded.birth_date));
        input.sex = Some(sex);
    }
    input.email = clean(input.email);
    if input.email.as_deref().is_some_and(|e| !valid_email(e)) {
        return Err(AppError::EmailInvalid);
    }
    input.phone = match clean(input.phone) {
        Some(p) => Some(normalize_phone(&p).ok_or(AppError::PhoneInvalid)?),
        None => None,
    };
    input.birth_country = country(input.birth_country)?;
    input.citizenship = country(input.citizenship)?;
    input.country = Some(country(input.country)?.unwrap_or_else(|| "IT".into()));
    input.province = clean(input.province).map(|p| p.to_uppercase());
    input.birth_place = clean(input.birth_place);
    input.street = clean(input.street);
    input.postal_code = clean(input.postal_code);
    input.city = clean(input.city);
    input.preferred_locale = clean(input.preferred_locale);
    Ok(input)
}

fn taken(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.constraint() == Some("person_tax_code") => AppError::TaxCodeTaken,
        _ => e.into(),
    }
}

/// Il codice fiscale c'è già in un'altra scheda.
pub(crate) fn tax_code_taken(e: laravel::Error) -> laravel::Error {
    let constraint = e
        .downcast_ref::<db::sqlx::Error>()
        .and_then(|e| e.as_database_error())
        .and_then(|e| e.constraint().map(str::to_owned));
    match constraint.as_deref() {
        Some("person_tax_code") => AppError::TaxCodeTaken.into(),
        _ => e,
    }
}

/// Inserisce una persona già validata (`validate`).
pub(crate) async fn store(p: PersonInput) -> laravel::Result<models::Person> {
    create!(models::Person {
        first_name: p.first_name,
        last_name: p.last_name,
        birth_date: p.birth_date,
        sex: p.sex,
        tax_code: p.tax_code,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: p.email,
        phone: p.phone,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country.unwrap_or_else(|| "IT".into()),
        preferred_locale: p.preferred_locale,
    })
    .await
}

/// Inserisce una persona già validata (`validate`): famiglie, import.
pub(crate) async fn insert(input: PersonInput) -> Result<Uuid, AppError> {
    Ok(store(input).await.map_err(taken)?.id)
}

/// Sostituisce i dati di una persona con quelli già validati (fusione).
pub(crate) async fn overwrite(id: Uuid, p: PersonInput) -> Result<(), AppError> {
    update!(models::Person::query().filter(models::Person::id.eq(id)) {
        first_name: p.first_name,
        last_name: p.last_name,
        birth_date: p.birth_date,
        sex: p.sex,
        tax_code: p.tax_code,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: p.email,
        phone: p.phone,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country.unwrap_or_else(|| "IT".into()),
        preferred_locale: p.preferred_locale,
        tax_code_status: "valid",
    })
    .await
    .map_err(taken)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telefoni() {
        assert_eq!(
            normalize_phone("333 123 4567").as_deref(),
            Some("+393331234567")
        );
        assert_eq!(
            normalize_phone("0039 045 1234567").as_deref(),
            Some("+390451234567")
        );
        assert_eq!(
            normalize_phone("+41 79 123 45 67").as_deref(),
            Some("+41791234567")
        );
        assert_eq!(normalize_phone("12"), None);
        assert_eq!(normalize_phone("+39 abc"), None);
    }

    #[test]
    fn email() {
        assert!(valid_email("anna@esempio.it"));
        assert!(!valid_email("anna@esempio"));
        assert!(!valid_email("anna esempio.it"));
        assert!(!valid_email("a b@esempio.it"));
    }
}
