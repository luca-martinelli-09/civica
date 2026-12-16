//! Il tema dell'ente: tavolozza e colore principale delle pagine. Si legge in `site`.

use crate::http::Valid;
use laravel::http::NoContent;

use crate::actions::site_theme::{Palette, set_colors};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::STRUCTURE_MANAGE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TenantThemeInput {
    pub palette: Palette,
    /// `#rrggbb`.
    pub accent: String,
}

/// Cambia i colori delle pagine dell'ente. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/theme", tag = "structure", request_body = TenantThemeInput,
    security(("session" = [])), responses((status = 204),
        (status = 400, body = ErrorBody, description = "`branding.color_invalid`"), (status = 403, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(t): Valid<TenantThemeInput>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    set_colors(current.tenant.id, t.palette, &t.accent).await?;
    Ok(NoContent)
}
