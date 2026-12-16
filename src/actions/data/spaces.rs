//! Le query di `http::handlers::spaces`.

use laravel::db;
use serde::Serialize;
use uuid::Uuid;

use crate::models;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Space {
    pub id: Uuid,
    pub section_id: Uuid,
    pub parent_space_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub capacity: Option<i32>,
    pub active: bool,
    /// Tipologia, stato di prenotazione e tag (si cambiano nelle impostazioni di prenotazione).
    pub kind: String,
    pub booking_status: String,
    #[db(json)]
    pub tags: Vec<String>,
}

/// Gli spazi dell'ente in ordine di nome, coi nomi nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<Space>> {
    // i tag (jsonb) arrivano come array, che il query builder legge
    db::table("space")
        .select(["id", "section_id", "parent_space_id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["capacity", "active", "kind", "booking_status"])
        .add_select([db::raw!("to_jsonb(tags)").alias("tags")])
        .order_by("name")
        .get()
        .await
}

/// Se una lista d'ingresso dello spazio ha registrato qualcuno.
pub async fn has_checkins(space: Uuid) -> laravel::Result<bool> {
    let lists = db::table("checkin_list")
        .filter(db::col("space_id").eq(space))
        .pluck::<Uuid>("id")
        .await?;
    db::table("checkin")
        .filter(db::col("checkin_list_id").is_in(lists))
        .exists()
        .await
}
