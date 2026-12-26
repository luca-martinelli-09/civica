//! L'accettazione di un codice di condotta dal portale, per sé o per un minore di cui si è tutori.

use crate::http::Valid;
use laravel::http::NoContent;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalAcceptInput {
    pub conduct_code_id: Uuid,
    pub person_id: Uuid,
}

/// Accetta il codice per sé o per un minore di cui si è tutori. Basta l'accesso.
#[utoipa::path(post, path = "/portal/conduct/acceptance", tag = "safeguarding", request_body = PortalAcceptInput,
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<PortalAcceptInput>,
) -> laravel::Result<NoContent> {
    let person = crate::actions::portal::visible(current.person_id, a.person_id).await?;
    // per un minore accetta chi può firmare per lui
    if person.relation == "ward"
        && !crate::actions::signatures::signing_guardians(a.person_id)
            .await?
            .contains(&current.person_id)
    {
        return Err(crate::error::AppError::Forbidden("guardianship.limited").into());
    }
    crate::actions::safeguarding::accept(a.conduct_code_id, a.person_id, "portal", current.id)
        .await?;
    Ok(NoContent)
}
