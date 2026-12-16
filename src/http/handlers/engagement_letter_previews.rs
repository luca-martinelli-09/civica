//! L'anteprima della lettera d'incarico: pagina HTML, non salva niente.

use axum::response::Response;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::document_templates::{file, preview_with};
use crate::actions::staff::letter_data;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::StaffPolicy;

/// La lettera d'incarico come uscirà emettendola adesso, da controllare prima. Pagina HTML, non
/// salva niente. Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements/{engagement}/letter/preview", tag = "staff", params(("engagement" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "Pagina HTML", content_type = "text/html"),
              (status = 404, body = ErrorBody)))]
pub async fn store(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    current.authorize(StaffPolicy::manage, ()).await?;
    let (person, extra) = letter_data(&current.tenant.default_locale, id).await?;
    let page = preview_with(&current, "lettera-incarico", person, extra).await?;
    Ok(file(page.into_bytes(), "text/html; charset=utf-8", None)?)
}
