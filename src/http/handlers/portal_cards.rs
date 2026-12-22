//! Le tessere di una persona della famiglia, col QR per la verifica allo sportello, e in PDF.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

use crate::actions::data::portal_cards::CardPage;
pub use crate::actions::data::portal_cards::{CARD_SELECT, PortalCard};
use crate::actions::membership_cards::{page, qr_svg, verify_url};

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
        card.verify_url = verify_url(&origin, &card.code);
        card.qr_svg = qr_svg(&card.verify_url, 180)?;
        card.google_wallet =
            crate::actions::google_wallet::available(&state, card.legal_entity_id).await?;
        card.page = match page(&current.tenant, id, &card.code, &origin).await {
            Ok(found) => found.map(|(_, html, paper)| {
                let (width, height) = paper.css_pixels();
                CardPage {
                    html,
                    width,
                    height,
                }
            }),
            // un modello dell'ente con un errore non toglie la tessera: restano i dati e il QR
            Err(AppError::TemplateInvalid(reason)) => {
                tracing::warn!(reason, "modello della tessera non valido");
                None
            }
            Err(e) => return Err(e.into()),
        };
    }
    Ok(Json(rows))
}
