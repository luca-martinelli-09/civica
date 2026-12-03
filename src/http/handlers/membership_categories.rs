//! La categoria di un socio.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership;
use crate::models::{Membership, MembershipPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CategoryChange {
    pub category: String,
}

/// Cambia la categoria di un socio (es. da allievo a ordinario). Permesso `membership.admit`.
#[utoipa::path(put, path = "/memberships/{membership}/category", tag = "members", params(("membership" = Uuid, Path)),
    request_body = CategoryChange, security(("session" = [])),
    responses((status = 204, description = "Cambiata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<CategoryChange>,
) -> laravel::Result<NoContent> {
    let category = c.category.trim();
    if category.is_empty() {
        return Err(AppError::MembershipInvalid.into());
    }
    current.authorize(MembershipPolicy::admit, ()).await?;
    let done =
        update!(Membership::query().filter(Membership::id.eq(id) & Membership::is_active()) {
            category,
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "cambio di categoria").await?;
    Ok(NoContent)
}
