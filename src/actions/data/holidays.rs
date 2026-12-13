//! Le query di `http::handlers::holidays`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::actions::holidays::HOLIDAY;

/// Quante lezioni ha segnato ciascuna festività.
pub async fn lessons(ids: &[Uuid]) -> laravel::Result<Vec<(Uuid, i64)>> {
    db::table("occurrence")
        .select(("holiday_id", col("*").count().alias("lessons")))
        .filter(col("holiday_id").is_in(ids) & col("state").eq(HOLIDAY))
        .group_by(["holiday_id"])
        .get()
        .await
}

/// Le lezioni segnate dalla festività e non ancora registrate tornano da registrare.
pub async fn release(id: Uuid) -> laravel::Result<()> {
    db::table("occurrence")
        .filter(col("holiday_id").eq(id) & col("state").eq(HOLIDAY))
        .filter(col("recorded_at").is_null())
        .update(values! { state: None::<String>, holiday_id: None::<Uuid> })
        .await?;
    Ok(())
}
