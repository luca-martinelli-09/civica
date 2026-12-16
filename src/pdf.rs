//! Servizio PDF isolato (Gotenberg con Chromium, `PDF_SERVICE_URL`): la pagina arriva come file
//! HTML completo, senza JavaScript e senza poter raggiungere indirizzi esterni (compose.yaml).

use std::sync::LazyLock;
use std::time::Duration;

use reqwest::multipart::{Form, Part};

use crate::error::AppError;

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(40))
        // una connessione per PDF: nei test ogni prova ha il suo runtime, e quella tenuta in serbo da
        // un altro cade quando lui finisce
        .pool_max_idle_per_host(0)
        .build()
        .expect("client HTTP")
});

#[derive(Clone, Copy, Debug)]
pub enum Paper {
    A4,
    A4Landscape,
    A6,
    /// Tessera formato carta di credito (85,6 × 54 mm).
    Card,
}

/// Larghezza e altezza in pollici, come le chiede Chromium.
fn size(paper: Paper) -> (f64, f64) {
    match paper {
        Paper::A4 => (8.27, 11.69),
        Paper::A4Landscape => (11.69, 8.27),
        Paper::A6 => (4.13, 5.83),
        Paper::Card => (3.370, 2.126),
    }
}

/// Converte una pagina HTML in PDF; con `pdfa` in PDF/A-2b per i documenti da conservare.
pub async fn render(
    service: Option<&str>,
    html: String,
    paper: Paper,
    pdfa: bool,
) -> Result<Vec<u8>, AppError> {
    let service = service.ok_or(AppError::PdfUnavailable)?;
    let (width, height) = size(paper);
    let margin = if matches!(paper, Paper::Card) {
        "0"
    } else {
        "0.4"
    };
    let mut form = Form::new()
        .part(
            "files",
            Part::text(html)
                .file_name("index.html")
                .mime_str("text/html")
                .expect("tipo fisso"),
        )
        .text("paperWidth", width.to_string())
        .text("paperHeight", height.to_string())
        .text("marginTop", margin)
        .text("marginBottom", margin)
        .text("marginLeft", margin)
        .text("marginRight", margin)
        .text("printBackground", "true");
    if pdfa {
        form = form.text("pdfa", "PDF/A-2b");
    }
    let res = CLIENT
        .post(format!("{service}/forms/chromium/convert/html"))
        .multipart(form)
        .send()
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "servizio PDF non raggiungibile");
            AppError::PdfUnavailable
        })?;
    if !res.status().is_success() {
        let status = res.status();
        let body = res.text().await.unwrap_or_default();
        tracing::error!(%status, body, "servizio PDF");
        return Err(AppError::PdfUnavailable);
    }
    Ok(res
        .bytes()
        .await
        .map_err(|_| AppError::PdfUnavailable)?
        .to_vec())
}
