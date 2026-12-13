//! Le festività nazionali italiane di un anno, aggiunte in blocco.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::holidays::{apply, national};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::HolidayPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NationalInput {
    pub year: i32,
}

/// Aggiunge le festività nazionali di un anno, saltando i giorni che hanno già una festività.
/// Restituisce quante ne ha aggiunte. Permesso `structure.manage`.
#[utoipa::path(post, path = "/holidays/national", tag = "register", request_body = NationalInput,
    security(("session" = [])), responses((status = 200, body = i64)))]
pub async fn store(
    current: CurrentAccount,
    Valid(n): Valid<NationalInput>,
) -> laravel::Result<Json<i64>> {
    if !(2000..=2100).contains(&n.year) {
        return Err(AppError::OccurrenceInvalid("anno".into()).into());
    }
    current.authorize(HolidayPolicy::manage, ()).await?;
    let mut added = 0;
    for (day, name) in national(n.year) {
        let done = crate::actions::data::national_holidays::add_if_free(day, name).await?;
        added += done as i64;
    }
    apply(None).await?;
    Ok(Json(added))
}
