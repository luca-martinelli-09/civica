//! Organi dell'ente con le cariche in corso e lo storico; la pubblicazione nella pagina trasparenza.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::governance::ensure_defaults;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, GovernancePolicy};

pub use crate::actions::data::bodies::Body;

/// Gli organi con le cariche in corso. Permesso `person.read`.
#[utoipa::path(get, path = "/bodies", tag = "governance", security(("session" = [])),
    responses((status = 200, body = Vec<Body>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Body>>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    let rows = crate::actions::data::bodies::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BodyInput {
    pub code: String,
    pub name: String,
    pub body_type: String,
    pub legal_entity_id: Uuid,
}

/// Crea o aggiorna un organo per codice. Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies", tag = "governance", request_body = BodyInput, security(("session" = [])),
    responses((status = 200, body = Saved), (status = 400, body = ErrorBody, description = "`governance.invalid`")))]
pub async fn upsert(
    current: CurrentAccount,
    Valid(b): Valid<BodyInput>,
) -> laravel::Result<Json<Saved>> {
    if b.name.trim().is_empty() {
        return Err(AppError::GovernanceInvalid("nome dell'organo".into()).into());
    }
    current.authorize(GovernancePolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_defaults(locale).await?;
    let id = crate::actions::data::bodies::upsert(
        &b.code,
        b.legal_entity_id,
        &b.body_type,
        b.name.trim(),
        locale,
    )
    .await?;
    Ok(Json(Saved { id }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BodyPublished {
    pub published: bool,
}

/// Mostra o toglie l'organo, con le sue cariche e i compensi, nella pagina trasparenza.
/// Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies/{body}/published", tag = "governance", params(("body" = Uuid, Path)),
    request_body = BodyPublished, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update_published(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<BodyPublished>,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    let done = update!(models::Body::query().filter(models::Body::id.eq(id)) {
        published: p.published,
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
