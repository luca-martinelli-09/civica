//! La disiscrizione in un clic dal link di un'email, senza accesso.

use laravel::db::{self, col};
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::notifications::set;
use crate::auth::token_hash;
use crate::error::{AppError, ErrorBody};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Unsubscribe {
    pub category: String,
}

/// Che cosa disiscrive il link di un'email. Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/unsubscribe/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 200, body = Unsubscribe), (status = 404, body = ErrorBody)))]
pub async fn show(
    _tenant: crate::tenancy::Tenant,
    Params(token): Params<String>,
) -> laravel::Result<Json<Unsubscribe>> {
    let category: String = db::table("unsubscribe_token")
        .filter(col("token_hash").eq(token_hash(&token)))
        .value("category")
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(Unsubscribe { category }))
}

/// Disiscrizione in un clic (anche dal client di posta, RFC 8058): spegne solo quella categoria,
/// ricevute e solleciti continuano. Pubblica, senza accesso.
#[utoipa::path(post, path = "/public/unsubscribe/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn store(
    _tenant: crate::tenancy::Tenant,
    Params(token): Params<String>,
) -> laravel::Result<NoContent> {
    let (person, category): (Uuid, String) = db::table("unsubscribe_token")
        .select(["person_id", "category"])
        .filter(col("token_hash").eq(token_hash(&token)))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    set(person, &category, false).await?;
    Ok(NoContent)
}
