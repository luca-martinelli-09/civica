//! I figli minorenni aggiunti dal portale: nasce la scheda e chi accede ne diventa genitore. Un
//! figlio già in anagrafica (stesso codice fiscale) non si collega da qui: lo collega la segreteria,
//! perché il codice fiscale non prova la parentela.

use crate::http::Valid;
use chrono::Months;
use laravel::http;
use serde_json::json;

use crate::actions::families::parent_of;
use crate::actions::persons::PersonInput;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::guardianships::Created;
use crate::models::{Guardianship, Sex};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewChild {
    pub first_name: String,
    pub last_name: String,
    #[schema(value_type = NaiveDate)]
    pub birth_date: laravel::time::civil::Date,
    /// Facoltativo; se c'è deve tornare con data di nascita e sesso.
    pub tax_code: Option<String>,
    pub sex: Option<Sex>,
}

/// Figli che un account collega da sé dal portale; oltre, la segreteria.
const MAX_CHILDREN: u64 = 10;

/// Aggiunge un figlio minorenne: nasce la sua scheda e chi accede ne diventa genitore con tutti i
/// permessi. Un codice fiscale già in anagrafica risponde `person.tax_code_taken`: quel figlio lo
/// collega la segreteria. Basta l'accesso, fino a 10 figli con la tutela in corso
/// (`family.too_many_children`).
#[utoipa::path(post, path = "/portal/children", tag = "portal", request_body = NewChild,
    security(("session" = [])),
    responses((status = 201, body = Created),
              (status = 400, body = ErrorBody, description = "`family.not_minor`, `family.too_many_children`, `person.name_required`, `person.tax_code_invalid`, `person.tax_code_mismatch`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<NewChild>,
) -> laravel::Result<http::Created<Created>> {
    let today = crate::tenancy::today_offline();
    let birth_date = to_naive(c.birth_date);
    let adult_from = today.checked_sub_months(Months::new(18 * 12));
    if birth_date > today || adult_from.is_some_and(|d| birth_date <= d) {
        return Err(AppError::FamilyNotMinor.into());
    }
    let children = Guardianship::query()
        .filter(Guardianship::guardian_id.eq(current.person_id))
        .filter(Guardianship::valid_to.is_null())
        .count()
        .await?;
    if children >= MAX_CHILDREN {
        return Err(AppError::FamilyTooManyChildren.into());
    }
    let input = crate::actions::persons::validate(
        PersonInput {
            first_name: c.first_name,
            last_name: c.last_name,
            birth_date: Some(from_naive(birth_date)),
            tax_code: c.tax_code,
            sex: c.sex,
            ..Default::default()
        },
        today,
    )?;
    let child = match crate::actions::persons::insert(input).await {
        // la risposta dice che il codice fiscale è già in anagrafica: non se ne provano tanti
        Err(AppError::TaxCodeTaken)
            if crate::guard::hit(&format!("child-tax-code|{}", current.id), 86_400).await? > 5 =>
        {
            return Err(AppError::RateLimited.into());
        }
        made => made?,
    };
    events::emit(
        "person.created",
        "person",
        child,
        json!({"channel": "portal"}),
    )
    .await?;
    parent_of(current.person_id, child).await?;
    Ok(http::Created(Created { id: child }))
}
