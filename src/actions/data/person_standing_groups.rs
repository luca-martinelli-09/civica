//! Le query di `http::handlers::person_standing_groups`.

use uuid::Uuid;

use crate::actions::data::standing_group_members::{GroupMember, MEMBER_SELECT};
use crate::sql::Fetch as _;

/// I gruppi di una persona, con lo storico: prima quelli in corso, poi i più recenti.
pub async fn list(locale: &str, person: Uuid) -> laravel::Result<Vec<GroupMember>> {
    // SQL: come i membri di un gruppo (`MEMBER_SELECT`)
    crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where m.person_id = $2 order by m.valid_to is not null, m.valid_from desc"
    ))
    .bind(locale)
    .bind(person)
    .all()
    .await
}
