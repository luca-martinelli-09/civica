//! Il giorno di un'iscrizione, da correggere quando è stata registrata dopo (a mano o con un
//! trasferimento di dati): le rate restano come sono, le loro scadenze si correggono a parte.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Enrollment, EnrollmentPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EnrollmentDate {
    /// Il giorno dell'iscrizione, non nel futuro.
    #[schema(value_type = chrono::NaiveDate)]
    pub enrolled_on: laravel::time::civil::Date,
}

/// Corregge il giorno dell'iscrizione (e dell'attivazione, se è attiva). Permesso `enrollment.write`.
#[utoipa::path(put, path = "/enrollments/{enrollment}/date", tag = "offers", params(("enrollment" = Uuid, Path)),
    request_body = EnrollmentDate, security(("session" = [])),
    responses((status = 204, description = "Corretto"),
              (status = 400, body = ErrorBody, description = "`offer.invalid`: giorno nel futuro"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<EnrollmentDate>,
) -> laravel::Result<NoContent> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let day = crate::support::time::to_naive(d.enrolled_on);
    if day > crate::tenancy::today().await? {
        return Err(AppError::OfferInvalid("data d'iscrizione".into()).into());
    }
    if !Enrollment::query()
        .filter(Enrollment::id.eq(id))
        .exists()
        .await?
    {
        return Err(AppError::NotFound.into());
    }
    crate::actions::enrollments::set_enrolled_on(id, day).await?;
    Ok(NoContent)
}
