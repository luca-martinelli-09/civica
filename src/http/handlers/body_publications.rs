//! La pubblicazione di un organo nella pagina trasparenza, con le sue cariche e i compensi.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, GovernancePolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BodyPublished {
    pub published: bool,
}

/// Mostra o toglie l'organo, con le sue cariche e i compensi, nella pagina trasparenza.
/// Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies/{body}/publication", tag = "governance", params(("body" = Uuid, Path)),
    request_body = BodyPublished, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update(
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
