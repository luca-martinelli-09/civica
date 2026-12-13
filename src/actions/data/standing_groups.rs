//! Le query di `http::handlers::standing_groups`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::models;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct StandingGroup {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub section_id: Uuid,
    /// Elenco di opzioni con le posizioni; assente = senza posizioni.
    pub position_list_id: Option<Uuid>,
    pub active: bool,
    /// Persone che ne fanno parte oggi.
    pub members: i64,
}

/// I gruppi stabili, prima gli attivi, con quanti ne fanno parte oggi e il nome nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<StandingGroup>> {
    let members = db::table("standing_group_membership as m")
        .select([col("*").count()])
        .filter(col("m.standing_group_id").eq(col("g.id")) & col("m.valid_to").is_null());
    db::table("standing_group as g")
        .select(["g.id", "g.code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["g.section_id", "g.position_list_id", "g.active"])
        .add_select([members.alias("members")])
        .order_by(db::raw!("not g.active").asc())
        .order_by("name")
        .get()
        .await
}
