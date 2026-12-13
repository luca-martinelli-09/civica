//! Le query di `http::handlers::bookable_spaces`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Gli spazi che si prenotano (tutti, o solo `space`), nell'ordine del nome.
pub async fn bookable(space: Option<Uuid>) -> laravel::Result<Vec<(Uuid,)>> {
    // SQL: gli spazi che si prenotano (come in `Schedule::load`), nell'ordine del nome
    crate::sql::query(
        "select id from space where active and booking_status in ('published', 'hidden')
           and ($1::uuid is null or id = $1) order by name_i18n ->> 'it', id",
    )
    .bind(space)
    .all()
    .await
}
