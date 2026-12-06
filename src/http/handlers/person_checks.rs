//! I controlli di coerenza che scattano oggi su una persona.

use laravel::http::Json;

use crate::actions::checks::{Finding, person_findings};
use crate::auth::CurrentAccount;
use crate::permissions::PERSON_READ;

/// Controlli che scattano oggi su una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/checks", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Finding>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<Finding>>> {
    let person = person.id;
    current.require(PERSON_READ).await?;
    let findings = person_findings(&current.tenant.default_locale, person, None).await?;
    Ok(Json(findings))
}
