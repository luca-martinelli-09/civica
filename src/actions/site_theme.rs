//! Il tema dell'ente per le pagine (portale e gestionale): tavolozza delle superfici, colore
//! principale e icona dell'app. I toni leggibili su chiaro e scuro li ricava il web
//! (`web/src/lib/site-theme.ts`).

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::actions::branding::{INK, image, on_paper, rgb, store_image, text_on};
use crate::actions::data::site_theme as data;
use crate::error::AppError;

/// Lato dell'icona dell'app, in pixel: il browser la riduce dove serve.
pub const ICON_SIDE: u32 = 512;

#[derive(
    Clone, Copy, Debug, Default, Deserialize, Serialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Palette {
    #[default]
    Carta,
    Neutro,
    Mare,
    Salvia,
    Lavanda,
    Rosa,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(default)]
pub struct SiteTheme {
    pub palette: Palette,
    /// `#rrggbb`.
    pub accent: String,
    /// Impronta dell'icona caricata; assente = l'iniziale dell'ente sul colore principale.
    pub icon: Option<String>,
}

impl Default for SiteTheme {
    fn default() -> Self {
        Self {
            palette: Palette::default(),
            accent: "#1f45b4".into(),
            icon: None,
        }
    }
}

pub async fn current(tenant: Uuid) -> Result<SiteTheme, AppError> {
    match data::find(tenant).await? {
        Some(saved) => serde_json::from_value(saved).map_err(|e| AppError::Internal(e.to_string())),
        None => Ok(SiteTheme::default()),
    }
}

/// Il colore dei documenti e delle email finché l'entità non ne ha uno suo: quello scelto
/// dall'ente, o l'inchiostro finché l'ente tiene il colore di serie.
pub async fn paper_color(tenant: Uuid) -> Result<String, AppError> {
    let accent = current(tenant).await?.accent;
    if accent == SiteTheme::default().accent {
        return Ok(INK.into());
    }
    Ok(on_paper(&accent))
}

pub async fn set_colors(tenant: Uuid, palette: Palette, accent: &str) -> Result<(), AppError> {
    let accent = accent.trim().to_lowercase();
    rgb(&accent).ok_or(AppError::ColorInvalid)?;
    data::merge(tenant, json!({"palette": palette, "accent": accent})).await?;
    Ok(())
}

/// Salva l'icona: un PNG quadrato di `ICON_SIDE` pixel, come lo prepara la pagina.
pub async fn set_icon(tenant: Uuid, png: &[u8]) -> Result<(), AppError> {
    if png_size(png) != Some((ICON_SIDE, ICON_SIDE)) {
        return Err(AppError::LogoInvalid);
    }
    let sha = store_image(png).await?;
    data::merge(tenant, json!({"icon": sha})).await?;
    Ok(())
}

pub async fn remove_icon(tenant: Uuid) -> Result<(), AppError> {
    data::merge(tenant, json!({"icon": null})).await?;
    Ok(())
}

/// L'icona con il suo tipo: quella caricata, o l'iniziale dell'ente sul colore principale.
pub async fn icon(tenant: &crate::tenancy::Tenant) -> Result<(String, Vec<u8>), AppError> {
    let theme = current(tenant.id).await?;
    if let Some(sha) = &theme.icon
        && let Some(found) = image(sha).await?
    {
        return Ok(found);
    }
    Ok((
        "image/svg+xml".into(),
        initial_svg(&tenant.name, &theme.accent).into_bytes(),
    ))
}

fn initial_svg(name: &str, accent: &str) -> String {
    // solo lettere e cifre: niente da proteggere nell'SVG
    let initial: String = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    let ink = text_on(accent);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><rect width="512" height="512" fill="{accent}"/><text x="256" y="256" dy=".35em" text-anchor="middle" font-family="Georgia, serif" font-size="280" fill="{ink}">{initial}</text></svg>"#
    )
}

/// Larghezza e altezza dall'intestazione di un PNG.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?.get(..16)?;
    if &header[4..8] != b"IHDR" {
        return None;
    }
    let side = |at: usize| Some(u32::from_be_bytes(header[at..at + 4].try_into().ok()?));
    Some((side(8)?, side(12)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misura_del_png() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend([0, 0, 2, 0, 0, 0, 1, 0]);
        assert_eq!(png_size(&png), Some((512, 256)));
        assert_eq!(png_size(&png[..18]), None);
        assert_eq!(png_size(b"GIF89a"), None);
    }

    #[test]
    fn iniziale_senza_segni() {
        assert!(initial_svg("«èpops» APS", "#1f45b4").contains(">È</text>"));
        assert!(initial_svg("<&>", "#1f45b4").contains("></text>"));
    }
}
