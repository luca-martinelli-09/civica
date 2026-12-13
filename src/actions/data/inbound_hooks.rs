//! Le query di `http::handlers::inbound_hooks`.

use laravel::db::{self, col};
use laravel::time::Timestamp;
use uuid::Uuid;

/// Un webhook in entrata con la lista e lo spazio dell'ingresso.
#[derive(db::FromRow)]
pub struct Row {
    pub id: Uuid,
    pub name: String,
    pub action: String,
    pub checkin_list_id: Option<Uuid>,
    pub target: Option<String>,
    pub active: bool,
    pub created_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    pub uses: i32,
}

/// I webhook in entrata dell'ente, dal più recente, coi nomi degli spazi nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<Row>> {
    db::table("inbound_hook as h")
        .left_join(
            "checkin_list as l",
            col("l.id").eq(col("h.checkin_list_id")),
        )
        .left_join(
            "space as s",
            col("s.tenant_id").eq(col("l.tenant_id")) & col("s.id").eq(col("l.space_id")),
        )
        .select(["h.id", "h.name", "h.action", "h.checkin_list_id"])
        .add_select([db::raw!(
            "coalesce(s.name_i18n ->> {locale}, s.name_i18n ->> 'it') || ' · ' || l.name"
        )
        .alias("target")])
        .add_select(["h.active", "h.created_at", "h.last_used_at", "h.uses"])
        .order_by(col("h.created_at").desc())
        .get()
        .await
}
