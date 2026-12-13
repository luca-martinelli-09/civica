//! I gruppi stabili di una persona, con lo storico.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::data::standing_group_members::GroupMember;
use crate::auth::CurrentAccount;
use crate::models::StandingGroupMembershipPolicy;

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
    let rows =
        crate::actions::data::person_standing_groups::list(&current.tenant.default_locale, person)
            .await?;
    Ok(Json(rows))
}
