//! La generazione delle occorrenze di un'offerta dai suoi calendari.

use crate::http::Valid;
use chrono::Days;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::register::{Generated, Skipped, Source, midnight, place, starts};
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
/// Permesso `offer.manage`.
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
    let plans = crate::actions::data::offer_occurrences::plans(offer).await?;
    let mut out = Generated {
        created: 0,
        skipped: vec![],
    };
    for (schedule, dtstart, minutes, rule, space, staff) in plans {
        for start in starts(dtstart, rule.as_deref(), from, to)? {
            let end = start + chrono::Duration::minutes(minutes.into());
            // ogni occorrenza nel suo savepoint: una occupata non ferma le altre
            let made = crate::sql::savepoint(async || {
                place(offer, Source::Schedule(schedule), start, end, space, staff).await
            })
            .await;
            match made {
                Ok(true) => out.created += 1,
                Ok(false) => {}
                Err(e @ (AppError::SpaceBusy | AppError::StaffBusy)) => {
                    out.skipped.push(Skipped {
                        starts_at: start,
                        reason: e.code().into(),
                    });
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    crate::actions::holidays::apply(Some(offer)).await?;
    Ok(Json(out))
}
