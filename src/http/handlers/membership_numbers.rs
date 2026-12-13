//! Il numero socio, cambiato a mano.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Authorizable as _;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Membership, MembershipPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NumberChange {
    pub member_number: i32,
}

/// Cambia il numero socio (es. per riprendere la numerazione delle tessere di prima). Il numero
/// resta unico nell'entità; vale anche per i soci cessati, che restano nel libro. Il cambio finisce
/// nella cronologia. Permesso `structure.manage`.
#[utoipa::path(put, path = "/memberships/{membership}/number", tag = "members", params(("membership" = Uuid, Path)),
    request_body = NumberChange, security(("session" = [])),
    responses((status = 204, description = "Cambiato"), (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`membership.number_taken`")))]
pub async fn update(
    current: CurrentAccount,
    mut membership: Membership,
    Valid(n): Valid<NumberChange>,
) -> laravel::Result<NoContent> {
    if !(1..=9_999_999).contains(&n.member_number) {
        return Err(AppError::MembershipInvalid.into());
    }
    current.authorize(MembershipPolicy::manage, ()).await?;
    update!(membership {
        member_number: n.member_number,
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::MemberNumberTaken,
        _ => e.into(),
    })?;
    Ok(NoContent)
}
