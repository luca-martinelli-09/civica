//! Le query di `http::handlers::portal_bookings`.

use uuid::Uuid;

use crate::actions::bookings::{Booking, bookings_sql};
use crate::sql::Fetch as _;

/// La prenotazione, coi nomi nella lingua data.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Booking>> {
    // SQL: la query delle prenotazioni (addebiti, quote e partecipanti in jsonb, text[])
    crate::sql::query_built(&format!("{} where b.id = $2", bookings_sql()))
        .bind(locale)
        .bind(id)
        .optional()
        .await
}
