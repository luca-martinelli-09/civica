//! Il widget per la pagina /widget/w/<codice>: cosa mostra e con che stile.

use laravel::http::Json;
use laravel::prelude::Params;

use crate::error::{AppError, ErrorBody};
use crate::http::handlers::widgets::{Widget, widget};
use crate::models;
use crate::tenancy::Tenant;

/// Il widget per la pagina /widget/w/<codice>: cosa mostra e con che stile. Nessun accesso.
#[utoipa::path(get, path = "/public/widgets/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = Widget), (status = 404, body = ErrorBody)))]
pub async fn show(_tenant: Tenant, Params(code): Params<String>) -> laravel::Result<Json<Widget>> {
    let row = models::Widget::query()
        .filter(models::Widget::code.eq(&code))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(widget(row)))
}
