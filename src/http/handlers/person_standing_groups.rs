//! I gruppi stabili di una persona, con lo storico.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::http::handlers::standing_group_members::{GroupMember, MEMBER_SELECT};
use crate::models::StandingGroupMembershipPolicy;
use crate::sql::Fetch as _;

/// Gruppi di una persona, con lo storico. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/standing-groups", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<GroupMember>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<GroupMember>>> {
    let person = person.id;
    current
        .authorize(StandingGroupMembershipPolicy::view_any, ())
        .await?;
    // SQL: come i membri di un gruppo (`MEMBER_SELECT`)
    let rows = crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where m.person_id = $2 order by m.valid_to is not null, m.valid_from desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(person)
    .all()
    .await?;
    Ok(Json(rows))
}
