//! Le query di `http::handlers::engagement_letters`.

use uuid::Uuid;

use crate::actions::staff::{ENGAGEMENTS, Engagement};
use crate::sql::Fetch as _;

/// L'incarico, coi nomi nella lingua data; `None` se non c'è.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Engagement>> {
    // SQL: `ENGAGEMENTS`, vedi `actions::staff`
    crate::sql::query_built(&format!("{ENGAGEMENTS} where g.id = $2"))
        .bind(locale)
        .bind(id)
        .optional()
        .await
}
