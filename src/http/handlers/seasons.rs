//! Stagioni dell'ente (es. `2026/27`), dove stanno le offerte.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::{Saved, db_error};
use crate::models::{self, SeasonPolicy, SeasonStatus};
use crate::support::time::to_naive;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Season {
    pub id: Uuid,
    pub code: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `draft`, `open`, `closed`.
    pub status: String,
}

impl From<models::Season> for Season {
    fn from(s: models::Season) -> Self {
        Self {
            id: s.id,
            code: s.code,
            starts_on: to_naive(s.starts_on),
            ends_on: to_naive(s.ends_on),
            status: s.status.code().to_owned(),
        }
    }
}

/// Le stagioni dalla più recente.
pub(crate) async fn all_seasons() -> Result<Vec<Season>, AppError> {
    let seasons = models::Season::query()
        .order_by(models::Season::starts_on.desc())
        .get()
        .await?;
    Ok(seasons.into_iter().map(Season::from).collect())
}

/// Stagioni dell'ente, dalla più recente, per scegliere dove sta un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/seasons", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Season>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Season>>> {
    current.authorize(SeasonPolicy::view_any, ()).await?;
    let rows = all_seasons().await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct SeasonInput {
    /// Es. `2026/27`.
    #[validate(required.message("structure.name_required"))]
    pub code: String,
    #[schema(value_type = NaiveDate)]
    pub starts_on: laravel::time::civil::Date,
    #[schema(value_type = NaiveDate)]
    pub ends_on: laravel::time::civil::Date,
    pub status: SeasonStatus,
}

fn validate_season(s: &SeasonInput) -> Result<String, AppError> {
    let code = s.code.trim();
    if s.ends_on <= s.starts_on {
        return Err(AppError::DatesInvalid);
    }
    Ok(code.to_owned())
}

/// Nuova stagione. Permesso `structure.manage`.
#[utoipa::path(post, path = "/seasons", tag = "structure", request_body = SeasonInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.name_required`, `structure.dates_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<SeasonInput>,
) -> laravel::Result<Created<Saved>> {
    let code = validate_season(&input)?;
    current.authorize(SeasonPolicy::manage, ()).await?;
    let id = create!(models::Season {
        code,
        starts_on: input.starts_on,
        ends_on: input.ends_on,
        status: input.status,
    })
    .await
    .map_err(db_error)?
    .id;
    Ok(Created(Saved { id }))
}

/// Modifica di una stagione (anche apertura e chiusura). Permesso `structure.manage`.
#[utoipa::path(put, path = "/seasons/{season}", tag = "structure", params(("season" = Uuid, Path)),
    request_body = SeasonInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update(
    current: CurrentAccount,
    mut season: models::Season,
    Valid(input): Valid<SeasonInput>,
) -> laravel::Result<NoContent> {
    let code = validate_season(&input)?;
    current.authorize(SeasonPolicy::manage, ()).await?;
    save!(season {
        code,
        starts_on: input.starts_on,
        ends_on: input.ends_on,
        status: input.status,
    })
    .await
    .map_err(db_error)?;
    Ok(NoContent)
}

/// Elimina una stagione senza attività, tessere né quote. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/seasons/{season}", tag = "structure", params(("season" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`season.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(SeasonPolicy::manage, ()).await?;
    removals::remove("season", id, "season.in_use").await?;
    Ok(NoContent)
}
