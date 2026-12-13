//! Account e ruoli di una persona.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::person_access::Assignment;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models;

#[derive(Serialize, utoipa::ToSchema)]
pub struct AccountInfo {
    pub id: Uuid,
    pub email: String,
    /// `invited`, `active`, `disabled`.
    pub status: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Access {
    pub account: Option<AccountInfo>,
    pub assignments: Vec<Assignment>,
}

/// Account e ruoli di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/access", tag = "roles", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Access), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn show(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Access>> {
    let person = person.id;
    current
        .authorize(models::PersonPolicy::view_any, ())
        .await?;
    let account = models::Account::query()
        .filter(models::Account::person_id.eq(person))
        .first()
        .await?
        .map(|a| AccountInfo {
            id: a.id,
            email: a.email,
            status: a.status,
        });
    let assignments = match &account {
        Some(a) => {
            crate::actions::data::person_access::assignments(&current.tenant.default_locale, a.id)
                .await?
        }
        None => vec![],
    };
    Ok(Json(Access {
        account,
        assignments,
    }))
}
