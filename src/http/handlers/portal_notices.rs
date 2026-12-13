//! Il testo di un'informativa dal portale, per una persona della famiglia: quella in vigore o una
//! a cui la persona ha dato o revocato il consenso (anche una versione superata).

use laravel::db::{self, col};
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::consents::Notice;
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models;

/// Il testo dell'informativa: se è in vigore, o se la persona ha uno storico su di lei. Basta
/// l'accesso; per una persona fuori dalla famiglia o un'altra informativa, 404.
#[utoipa::path(get, path = "/portal/people/{person}/notices/{notice}", tag = "portal",
    params(("person" = Uuid, Path), ("notice" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Notice), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params((person, notice)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Json<Notice>> {
    visible(current.person_id, person).await?;
    let n = models::Notice::find(notice)
        .await?
        .ok_or(AppError::NotFound)?;
    let in_force = n.published_at.is_some() && n.retired_at.is_none();
    let acted = db::table("consent")
        .filter(col("person_id").eq(person) & col("notice_id").eq(notice))
        .exists()
        .await?;
    if !in_force && !acted {
        return Err(AppError::NotFound.into());
    }
    Ok(Json(Notice::from(n)))
}
