//! Luoghi di nascita per il codice fiscale: comuni italiani e paesi esteri con il loro codice
//! catastale (dati ISTAT in `data/`, incorporati nel binario). Solo i comuni attuali: chi è nato in
//! un comune soppresso o fuso scrive il codice fiscale a mano.

use std::sync::LazyLock;

use axum::Json;
use axum::extract::Query;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::persons::Sex;

pub struct Place {
    pub name: &'static str,
    pub province: &'static str,
    pub code: &'static str,
}

fn rows(source: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    source
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split(';').collect())
}

static COMUNI: LazyLock<Vec<Place>> = LazyLock::new(|| {
    rows(include_str!("../data/comuni.csv"))
        .map(|r| Place {
            name: r[0],
            province: r[1],
            code: r[2],
        })
        .collect()
});

static PAESI: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| {
    rows(include_str!("../data/paesi.csv"))
        .map(|r| (r[0], r[1]))
        .collect()
});

/// Per confrontare i nomi: minuscolo, senza accenti né apostrofi e spazi doppi.
fn key(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' => 'a',
            'è' | 'é' | 'ê' => 'e',
            'ì' | 'í' => 'i',
            'ò' | 'ó' | 'ô' => 'o',
            'ù' | 'ú' | 'ü' => 'u',
            '\'' | '’' | '-' => ' ',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `Verona` o `Castro (LE)`: nome e sigla facoltativa.
fn split(text: &str) -> (String, Option<String>) {
    let text = text.trim();
    match text.rsplit_once('(') {
        Some((name, rest)) if rest.ends_with(')') => (
            key(name),
            Some(rest.trim_end_matches(')').trim().to_uppercase()),
        ),
        _ => (key(text), None),
    }
}

/// Codice catastale del comune; `None` se sconosciuto o se il nome è di più comuni e manca la sigla.
pub fn comune_code(text: &str) -> Option<&'static str> {
    let (name, province) = split(text);
    let mut found = COMUNI
        .iter()
        .filter(|p| key(p.name) == name && province.as_deref().is_none_or(|pr| pr == p.province));
    let first = found.next()?;
    found.next().is_none().then_some(first.code)
}

/// Codice catastale (Z…) di un paese estero dal codice ISO.
pub fn country_code(iso2: &str) -> Option<&'static str> {
    PAESI
        .iter()
        .find(|(iso, _)| iso.eq_ignore_ascii_case(iso2))
        .map(|(_, code)| *code)
}

/// Comuni che cominciano con il testo, per l'autocompletamento: `Nome (SIGLA)`.
pub fn search(text: &str, limit: usize) -> Vec<String> {
    let q = key(text);
    if q.chars().count() < 2 {
        return vec![];
    }
    let mut starts: Vec<&Place> = COMUNI
        .iter()
        .filter(|p| key(p.name).starts_with(&q))
        .collect();
    starts.sort_by_key(|p| (p.name.len(), p.name));
    starts
        .into_iter()
        .take(limit)
        .map(|p| format!("{} ({})", p.name, p.province))
        .collect()
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PlaceQuery {
    pub q: String,
}

/// Comuni per l'autocompletamento del luogo di nascita (`Nome (SIGLA)`).
#[utoipa::path(get, path = "/places", tag = "persons", params(PlaceQuery), security(("session" = [])),
    responses((status = 200, body = Vec<String>)))]
pub async fn places(_current: CurrentAccount, Query(q): Query<PlaceQuery>) -> Json<Vec<String>> {
    Json(search(&q.q, 10))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TaxCodeRequest {
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    pub sex: Option<Sex>,
    /// Comune italiano (`Verona` o `Castro (LE)`); per chi è nato all'estero vale `birth_country`.
    pub birth_place: Option<String>,
    /// ISO 3166 alpha-2; `IT` o vuoto = in Italia.
    pub birth_country: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ComputedTaxCode {
    pub tax_code: String,
}

/// Calcola il codice fiscale dai dati anagrafici, da controllare con quello vero (omocodie).
#[utoipa::path(post, path = "/tax-code", tag = "persons", request_body = TaxCodeRequest, security(("session" = [])),
    responses((status = 200, body = ComputedTaxCode),
              (status = 400, body = ErrorBody, description = "`tax_code.data_missing`, `tax_code.place_unknown`")))]
pub async fn compute(
    _current: CurrentAccount,
    Json(r): Json<TaxCodeRequest>,
) -> Result<Json<ComputedTaxCode>, AppError> {
    let (Some(birth), Some(sex)) = (r.birth_date, r.sex) else {
        return Err(AppError::TaxCodeDataMissing);
    };
    if r.first_name.trim().is_empty() || r.last_name.trim().is_empty() {
        return Err(AppError::TaxCodeDataMissing);
    }
    let abroad = r
        .birth_country
        .as_deref()
        .filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("IT"));
    let place = match abroad {
        Some(country) => country_code(country),
        None => comune_code(
            r.birth_place
                .as_deref()
                .ok_or(AppError::TaxCodeDataMissing)?,
        ),
    }
    .ok_or(AppError::PlaceUnknown)?;
    Ok(Json(ComputedTaxCode {
        tax_code: crate::tax_code::compute(
            &r.first_name,
            &r.last_name,
            birth,
            sex == Sex::F,
            place,
        ),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comuni_e_paesi() {
        assert_eq!(comune_code("Verona"), Some("L781"));
        assert_eq!(comune_code("sona (vr)"), Some("I826"));
        assert_eq!(comune_code("Castro"), None, "due comuni con lo stesso nome");
        assert_eq!(comune_code("Castro (LE)"), Some("M261"));
        assert_eq!(comune_code("Nonesiste"), None);
        assert_eq!(country_code("fr"), Some("Z110"));
        assert!(search("veron", 5).contains(&"Verona (VR)".to_owned()));
    }
}
