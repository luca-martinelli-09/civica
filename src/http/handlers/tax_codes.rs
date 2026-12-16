//! Codice fiscale calcolato dai dati anagrafici.

use crate::http::Valid;
use laravel::http::Json;
use serde::Serialize;

use crate::actions::places::{comune_code, country_code};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::Sex;
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TaxCodeRequest {
    pub first_name: String,
    pub last_name: String,
    #[schema(value_type = Option<NaiveDate>)]
    pub birth_date: Option<laravel::time::civil::Date>,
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
pub async fn store(
    _current: CurrentAccount,
    Valid(r): Valid<TaxCodeRequest>,
) -> laravel::Result<Json<ComputedTaxCode>> {
    Ok(Json(compute(&r)?))
}

pub(crate) fn compute(r: &TaxCodeRequest) -> Result<ComputedTaxCode, AppError> {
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
    Ok(ComputedTaxCode {
        tax_code: crate::tax_code::compute(
            &r.first_name,
            &r.last_name,
            to_naive(birth),
            sex == Sex::F,
            place,
        ),
    })
}
