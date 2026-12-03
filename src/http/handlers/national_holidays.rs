//! Le festività nazionali italiane di un anno, aggiunte in blocco.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::holidays::{apply, national};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::HolidayPolicy;
use crate::sql::Fetch as _;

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
        // SQL: `insert … where not exists` in una sola istruzione (leggere e poi scrivere darebbe doppioni)
        let done = crate::sql::query(
            "insert into holiday (starts_on, ends_on, name) select $1, $1, $2
             where not exists (select 1 from holiday where $1 between starts_on and ends_on)",
        )
        .bind(day)
        .bind(name)
        .exec()
        .await?;
        added += done as i64;
    }
    apply(None).await?;
    Ok(Json(added))
}
