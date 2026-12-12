//! Note degli operatori su una prenotazione: sono note della persona che ha prenotato che
//! ricordano la prenotazione (stessa visibilità, stessi permessi); si modificano e si tolgono da
//! `/notes/{note}` come le altre.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::notes::{NoteInput, NoteItem, NoteSaved, visible_notes, write};
use crate::models::{Booking, PersonNotePolicy};
use crate::permissions::PERSON_READ;

/// Le note di una prenotazione, le fissate in cima. Permesso `person.read`.
#[utoipa::path(get, path = "/bookings/{booking}/notes", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<NoteItem>), (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<Json<Vec<NoteItem>>> {
    current.require(PERSON_READ).await?;
    Booking::find(booking).await?.ok_or(AppError::NotFound)?;
    Ok(Json(
        visible_notes(&current, "n.booking_id", booking).await?,
    ))
}

/// Nuova nota su una prenotazione, anche nella scheda di chi ha prenotato. Permesso `person.write`.
#[utoipa::path(post, path = "/bookings/{booking}/notes", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 201, body = NoteSaved),
              (status = 400, body = ErrorBody, description = "`note.empty`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(input): Valid<NoteInput>,
) -> laravel::Result<Created<NoteSaved>> {
    current.authorize(PersonNotePolicy::create, ()).await?;
    let booking = Booking::find(booking).await?.ok_or(AppError::NotFound)?;
    let id = write(
        &current,
        &input,
        Some(booking.person_id),
        None,
        Some(booking.id),
    )
    .await?;
    Ok(Created(NoteSaved { id }))
}
