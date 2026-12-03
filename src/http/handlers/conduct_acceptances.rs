//! Accettazioni del codice di condotta firmate su carta.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::safeguarding::accept;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::SafeguardingPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AcceptanceInput {
    pub conduct_code_id: Uuid,
}

/// Registra l'accettazione firmata su carta. Permesso `safeguarding.manage`.
#[utoipa::path(post, path = "/persons/{person}/conduct-acceptance", tag = "safeguarding",
    params(("person" = Uuid, Path)), request_body = AcceptanceInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(a): Valid<AcceptanceInput>,
) -> laravel::Result<NoContent> {
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    accept(a.conduct_code_id, person, "paper", current.id).await?;
    Ok(NoContent)
}
