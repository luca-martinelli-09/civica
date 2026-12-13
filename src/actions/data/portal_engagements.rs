//! Le query di `http::handlers::portal_engagements`.

use uuid::Uuid;

use crate::actions::staff::{ENGAGEMENTS, Engagement};
use crate::sql::Fetch as _;

/// Gli incarichi in corso o futuri della persona, dal primo che comincia.
pub async fn current_of(locale: &str, person_id: Uuid) -> laravel::Result<Vec<Engagement>> {
    // SQL: `ENGAGEMENTS` di `actions::staff`, filtrato per persona e incarichi non conclusi
    crate::sql::query_built(&format!(
        "{ENGAGEMENTS} where g.person_id = $2 and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date) order by g.valid_from"
    ))
    .bind(locale)
    .bind(person_id)
    .all()
    .await
}
