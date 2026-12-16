//! Identità visiva per entità giuridica (analisi §20.3): logo e colori della carta intestata.
//! I colori passano un controllo di contrasto sulla carta bianca; il logo si salva per impronta,
//! così un documento emesso ritrova sempre quello con cui è nato.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::model::create;
use sha2::{Digest, Sha256};

use crate::error::AppError;
use crate::models::BrandAsset;

pub(crate) const MAX_LOGO: usize = 512 * 1024;
/// Contrasto minimo sul bianco per filetti e titoli (WCAG 2.1, elementi grafici e testo grande).
pub(crate) const MIN_CONTRAST: f64 = 3.0;
pub(crate) const INK: &str = "#1f1d1a";

pub(crate) fn rgb(hex: &str) -> Option<[f64; 3]> {
    let hex = hex
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(f64::from);
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Luminanza relativa WCAG.
fn luminance([r, g, b]: [f64; 3]) -> f64 {
    let lin = |c: f64| {
        let c = c / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

pub fn contrast(a: &str, b: &str) -> f64 {
    let (Some(a), Some(b)) = (rgb(a), rgb(b)) else {
        return 1.0;
    };
    let (la, lb) = (luminance(a), luminance(b));
    let ratio = (la.max(lb) + 0.05) / (la.min(lb) + 0.05);
    (ratio * 100.0).round() / 100.0
}

/// Lo stesso colore, scurito quanto basta per leggersi sulla carta bianca.
pub(crate) fn on_paper(color: &str) -> String {
    let Some(channels) = rgb(color) else {
        return INK.into();
    };
    (0..=100)
        .rev()
        .map(|percent| {
            let [r, g, b] = channels.map(|c| (c * f64::from(percent) / 100.0).round() as u8);
            format!("#{r:02x}{g:02x}{b:02x}")
        })
        .find(|c| contrast(c, "#ffffff") >= MIN_CONTRAST)
        .unwrap_or_else(|| INK.into())
}

/// Il testo più leggibile sopra un colore: bianco o inchiostro.
pub fn text_on(color: &str) -> &'static str {
    if contrast(color, "#ffffff") >= contrast(color, INK) {
        "#ffffff"
    } else {
        INK
    }
}

/// Il logo di un'impronta come `data:` URL, per incorporarlo nella pagina del PDF.
pub async fn logo_url(sha256: &str) -> Result<Option<String>, AppError> {
    Ok(image(sha256)
        .await?
        .map(|(kind, bytes)| format!("data:{kind};base64,{}", STANDARD.encode(bytes))))
}

/// Tipo e contenuto dell'immagine di un'impronta.
pub(crate) async fn image(sha256: &str) -> Result<Option<(String, Vec<u8>)>, AppError> {
    let Some(BrandAsset {
        content_type: kind,
        path,
        ..
    }) = BrandAsset::find(sha256).await?
    else {
        return Ok(None);
    };
    let bytes = crate::files::get(crate::tenancy::current().await?, "immagini", &path).await?;
    Ok(Some((kind, bytes)))
}

/// Tipo dell'immagine dai primi byte, non dal nome del file; un SVG con script si rifiuta.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        let text = std::str::from_utf8(bytes).ok()?.to_lowercase();
        let svg =
            text.contains("<svg") && !text.contains("<script") && !text.contains("javascript:");
        // nessun riferimento esterno: il servizio PDF non li caricherebbe comunque
        (svg && !text.contains("href=\"http") && !text.contains("href='http"))
            .then_some("image/svg+xml")
    }
}

/// Salva un'immagine per impronta (PNG, JPEG, WebP o SVG, al massimo 512 KB).
pub(crate) async fn store_image(body: &[u8]) -> Result<String, AppError> {
    if body.is_empty() || body.len() > MAX_LOGO {
        return Err(AppError::LogoInvalid);
    }
    let kind = image_type(body).ok_or(AppError::LogoInvalid)?;
    let sha: String = Sha256::digest(body)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if BrandAsset::find(&sha).await?.is_none() {
        let path = crate::files::put(crate::tenancy::current().await?, "immagini", body).await?;
        create!(BrandAsset {
            sha256: &sha,
            content_type: kind,
            path,
        })
        .await?;
    }
    Ok(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrasto_wcag() {
        assert_eq!(contrast("#000000", "#ffffff"), 21.0);
        assert_eq!(contrast("#ffffff", "#ffffff"), 1.0);
        assert!(contrast("#767676", "#ffffff") >= 4.5);
        assert_eq!(rgb("#+f+f+f"), None);
        assert_eq!(rgb("#€€"), None, "niente panico fuori dall'ASCII");
        assert!(
            contrast("#f5d000", "#ffffff") < MIN_CONTRAST,
            "giallo su bianco non si legge"
        );
    }

    #[test]
    fn colore_sulla_carta() {
        assert_eq!(on_paper("#0b5394"), "#0b5394", "già leggibile: resta com'è");
        for pale in ["#f5d000", "#ffffff", "#80ff80"] {
            assert!(
                contrast(&on_paper(pale), "#ffffff") >= MIN_CONTRAST,
                "{pale}"
            );
        }
    }

    #[test]
    fn tipo_dai_byte() {
        assert_eq!(image_type(b"\x89PNG\r\n\x1a\nxxxx"), Some("image/png"));
        assert_eq!(
            image_type(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            Some("image/svg+xml")
        );
        assert_eq!(image_type(b"<svg><script>alert(1)</script></svg>"), None);
        assert_eq!(image_type(b"GIF89a"), None);
    }
}
