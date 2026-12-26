//! Le occorrenze di un'offerta: generate dai calendari o fuori calendario. La logica del registro è
//! in `actions::register`.

use crate::http::Valid;
use laravel::http::Created;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::register::may_add;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::Enrollment;
use crate::permissions::{OCCURRENCE_RECORD, covers_offer};
use crate::support::time::to_naive_datetime;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ExtraInput {
    /// Inizio, in ora locale.
    #[schema(value_type = NaiveDateTime)]
    pub starts_at: laravel::time::civil::DateTime,
    pub duration_minutes: i32,
    /// Assente = chi la registra, se insegna.
    pub staff_person_id: Option<Uuid>,
    pub space_id: Option<Uuid>,
    /// L'allievo, per le offerte a lezione individuale (obbligatorio lì).
    pub enrollment_id: Option<Uuid>,
}

/// Una lezione fuori calendario: senza orario dell'offerta né assegnazione, per le lezioni
/// estemporanee o per chi non lavora a orari fissi. Occupa insegnante e spazio come le altre.
/// Permesso `occurrence.record`, o l'insegnante che insegna già nell'offerta, per sé.
#[utoipa::path(post, path = "/offers/{offer}/occurrences", tag = "register", params(("offer" = Uuid, Path)),
    request_body = ExtraInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`occurrence.staff_busy`, `space.busy`")))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(x): Valid<ExtraInput>,
) -> laravel::Result<Created<Saved>> {
    if !(5..=600).contains(&x.duration_minutes) {
        return Err(AppError::OccurrenceInvalid("la durata va da 5 a 600 minuti".into()).into());
    }
    let delivery = crate::actions::data::offer_occurrences::delivery(offer)
        .await?
        .ok_or(AppError::NotFound)?;
    let individual = delivery.as_deref() == Some("individual");
    let staff = match x.staff_person_id {
        Some(s) => Some(s),
        None if !covers_offer(current.id, &[OCCURRENCE_RECORD], offer).await? => {
            Some(current.person_id)
        }
        None => None,
    };
    may_add(&current, offer, staff).await?;
    if let Some(e) = x.enrollment_id {
        let ours = Enrollment::query()
            .filter(Enrollment::id.eq(e) & Enrollment::offer_id.eq(offer))
            .exists()
            .await?;
        if !ours {
            return Err(
                AppError::OccurrenceInvalid("l'iscrizione non è di questa offerta".into()).into(),
            );
        }
    } else if individual {
        return Err(AppError::OccurrenceInvalid(
            "per una lezione individuale serve l'allievo".into(),
        )
        .into());
    }
    let (id, start, end) = crate::actions::data::offer_occurrences::insert_extra(
        offer,
        to_naive_datetime(x.starts_at),
        x.duration_minutes,
        staff,
        x.space_id,
        x.enrollment_id,
    )
    .await?;
    if let Some(space) = x.space_id {
        crate::actions::spaces::occupy(space, start, end, "occurrence", id).await?;
    }
    Ok(Created(Saved { id }))
}
