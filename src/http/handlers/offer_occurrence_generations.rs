//! La generazione delle occorrenze di un'offerta dai suoi calendari.

use crate::http::Valid;
use chrono::Days;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::register::{Generated, generate, midnight};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::Offer;
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct GenerateInput {
    /// Fino a questo giorno compreso; predefinita la fine dell'offerta, o 90 giorni.
    #[schema(value_type = Option<NaiveDate>)]
    pub until: Option<laravel::time::civil::Date>,
}

/// Genera le occorrenze dei calendari dall'inizio dell'offerta (o da oggi). Ripetibile: quelle
/// che ci sono già restano; quelle con spazio o insegnante occupati si saltano e si elencano.
/// Permesso `offer.manage` o `assignment.write` su tutto l'ente.
#[utoipa::path(post, path = "/offers/{offer}/occurrences/generation", tag = "register",
    params(("offer" = Uuid, Path)), request_body = GenerateInput, security(("session" = [])),
    responses((status = 200, body = Generated), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(g): Valid<GenerateInput>,
) -> laravel::Result<Json<Generated>> {
    crate::actions::register::require_course(&current, offer, Some(current.person_id)).await?;
    let o = Offer::find(offer).await?.ok_or(AppError::NotFound)?;
    let today = crate::tenancy::today().await?;
    let last = o.ends_on.map_or(today + Days::new(90), to_naive);
    let from = midnight(o.starts_on.map_or(today, to_naive));
    let to = midnight(g.until.map_or(last, |until| last.min(to_naive(until))) + Days::new(1));
    let out = generate(offer, None, from, to).await?;
    Ok(Json(out))
}
