//! I tipi di pratica, coi loro stati; i predefiniti nascono con l'ente (`actions::tenant_defaults`).

use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::models::PracticePolicy;

pub use crate::actions::data::practice_types::PracticeType;

/// I tipi di pratica. Permesso `practice.manage`.
#[utoipa::path(get, path = "/practice-types", tag = "practices", security(("session" = [])),
    responses((status = 200, body = Vec<PracticeType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PracticeType>>> {
    current.authorize(PracticePolicy::manage, ()).await?;
    let rows = crate::actions::data::practice_types::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}
