//! Le tessere di una persona della famiglia, col QR per la verifica allo sportello, e in PDF.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

pub use crate::actions::data::portal_cards::{CARD_SELECT, PortalCard};

/// Tessere di una persona della famiglia, con il QR per la verifica allo sportello. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PortalCard>), (status = 404, body = ErrorBody)))]
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Vec<PortalCard>>> {
    visible(current.person_id, id).await?;
    crate::actions::data::portal_cards::ensure_codes(id).await?;
    let mut rows =
        crate::actions::data::portal_cards::list(&current.tenant.default_locale, id).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    for card in &mut rows {
        card.verify_url = format!("{origin}/tessera/{}", card.code);
        card.qr_svg = qrcode::QrCode::new(card.verify_url.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(180, 180)
            .build();
    }
    Ok(Json(rows))
}
