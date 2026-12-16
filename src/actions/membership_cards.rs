//! La tessera del socio composta dal modello "tessera" dell'ente: la stessa pagina per il PDF e per
//! lo schermo.

use chrono::Datelike;
use serde_json::json;
use uuid::Uuid;

use crate::error::AppError;
use crate::pdf::Paper;
use crate::tenancy::Tenant;

/// Il QR di un testo in SVG, col lato minimo dato.
pub fn qr_svg(text: &str, side: u32) -> Result<String, AppError> {
    Ok(qrcode::QrCode::new(text.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(side, side)
        .build())
}

/// Dove si verifica una tessera.
pub fn verify_url(origin: &str, code: &str) -> String {
    format!("{origin}/tessera/{code}")
}

/// Numero di socio, pagina HTML e formato della tessera viva della persona col codice dato, se c'è.
pub async fn page(
    tenant: &Tenant,
    person: Uuid,
    code: &str,
    origin: &str,
) -> Result<Option<(i32, String, Paper)>, AppError> {
    let Some((number, category, until, entity)) =
        crate::actions::data::portal_cards::card(person, code).await?
    else {
        return Ok(None);
    };
    let until = until.map(crate::support::time::to_naive);
    let mut data = crate::actions::document_templates::context_for(
        tenant,
        "membership_card",
        Some(person),
        Some(entity),
        code,
    )
    .await?;
    data["membership"] = json!({
        "number": number,
        "year": until.map_or_else(|| crate::tenancy::today_offline().year(), |u| u.year()),
        "category": category,
        // vuota, non `null`: chi non ha ancora pagato la quota ha la tessera senza scadenza
        "valid_until": until.map(|u| u.to_string()).unwrap_or_default(),
    });
    let url = verify_url(origin, code);
    data["document"]["qr_svg"] = json!(qr_svg(&url, 90)?);
    data["document"]["verify_url"] = json!(url);
    // un ente che non ha mai aperto i modelli ha comunque la sua tessera
    if matches!(
        crate::layouts::latest("tessera").await,
        Err(AppError::NotFound)
    ) {
        crate::actions::document_templates::ensure_defaults().await?;
    }
    let (page, paper) = crate::layouts::render_latest("tessera", &data).await?;
    Ok(Some((number, page, paper)))
}
