//! Le query di `http::handlers::standing_group_members`.

use chrono::NaiveDate;
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct GroupMember {
    pub id: Uuid,
    pub standing_group_id: Uuid,
    pub group_name: String,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// Codice della posizione nell'elenco del gruppo.
    pub position: Option<String>,
    /// Etichetta della posizione.
    pub position_label: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
}

pub(crate) const MEMBER_SELECT: &str = "select m.id, m.standing_group_id,
        coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') as group_name, m.person_id, p.first_name, p.last_name,
        m.position,
        (select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
         where i.tenant_id = g.tenant_id and i.option_list_id = g.position_list_id and i.code = m.position) as position_label,
        m.valid_from, m.valid_to
     from standing_group_membership m
     join standing_group g on g.tenant_id = m.tenant_id and g.id = m.standing_group_id
     join person p on p.tenant_id = m.tenant_id and p.id = m.person_id";

/// Chi fa parte del gruppo (con `history` anche i periodi chiusi), per posizione e cognome.
pub async fn list(locale: &str, group: Uuid, history: bool) -> laravel::Result<Vec<GroupMember>> {
    // SQL: join con gruppo e persona, nomi ed etichetta della posizione dai jsonb i18n
    crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where m.standing_group_id = $2 and ($3 or m.valid_to is null)
         order by m.valid_to is not null, m.position nulls last, p.last_name, p.first_name, m.valid_from desc"
    ))
    .bind(locale)
    .bind(group)
    .bind(history)
    .all()
    .await
}

/// La posizione è una voce attiva dell'elenco del gruppo.
pub async fn position_exists(group: Uuid, position: &str) -> laravel::Result<bool> {
    db::table("standing_group as g")
        .join(
            "option_item as i",
            col("i.tenant_id").eq(col("g.tenant_id"))
                & col("i.option_list_id").eq(col("g.position_list_id")),
        )
        .filter(col("g.id").eq(group) & col("i.code").eq(position))
        .filter(col("i.active").eq(true))
        .exists()
        .await
}
