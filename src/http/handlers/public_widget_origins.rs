//! I siti autorizzati a mostrare i widget, per l'intestazione `frame-ancestors` delle pagine /widget.

use laravel::http::Json;

use crate::http::handlers::widget_origins::{WidgetOrigins, load};
use crate::tenancy::Tenant;

/// Siti autorizzati dell'ente del dominio, per l'intestazione delle pagine /widget. Nessun accesso.
#[utoipa::path(get, path = "/public/widget-origins", tag = "public",
    responses((status = 200, body = WidgetOrigins)))]
pub async fn index(_tenant: Tenant) -> laravel::Result<Json<WidgetOrigins>> {
    let origins = load().await?;
    Ok(Json(WidgetOrigins { origins }))
}
