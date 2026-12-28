//! Servizio PDF isolato (Gotenberg con Chromium, `PDF_SERVICE_URL`): la pagina arriva come file
//! HTML completo, senza JavaScript e senza poter raggiungere indirizzi esterni (compose.yaml).

use std::sync::LazyLock;
use std::time::Duration;

use reqwest::StatusCode;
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

impl Paper {
    /// Larghezza e altezza in pixel CSS (96 per pollice), per mostrare la pagina a schermo.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn css_pixels(self) -> (u32, u32) {
        let (width, height) = size(self);
        (
            (width * 96.0).round() as u32,
            (height * 96.0).round() as u32,
        )
    }
}

/// Una pagina composta, pronta da convertire.
pub struct Page {
    pub html: String,
    pub paper: Paper,
    /// PDF/A-2b, per i documenti da conservare.
    pub pdfa: bool,
}

impl Page {
    pub async fn render(self, service: Option<&str>) -> Result<Vec<u8>, AppError> {
        render(service, self.html, self.paper, self.pdfa).await
    }
}

/// Più PDF in uno solo, nell'ordine dato: ognuno comincia da una pagina nuova e tiene il suo formato.
pub async fn merge(service: Option<&str>, files: Vec<Vec<u8>>) -> Result<Vec<u8>, AppError> {
    let service = service.ok_or(AppError::PdfUnavailable)?;
    let files: Vec<axum::body::Bytes> = files.into_iter().map(Into::into).collect();
    // Gotenberg unisce in ordine alfabetico di nome
    let form = || {
        files
            .iter()
            .enumerate()
            .fold(Form::new(), |form, (i, file)| {
                let part = Part::stream_with_length(file.clone(), file.len() as u64)
                    .file_name(format!("{i:05}.pdf"))
                    .mime_str("application/pdf")
                    .expect("tipo fisso");
                form.part("files", part)
            })
    };
    send(format!("{service}/forms/pdfengines/merge"), form).await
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
    let form = || {
        let mut form = Form::new()
            .part(
                "files",
                Part::text(html.clone())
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
        form
    };
    send(format!("{service}/forms/chromium/convert/html"), form).await
}

async fn send(url: String, form: impl Fn() -> Form) -> Result<Vec<u8>, AppError> {
    let mut attempt = 1;
    let res = loop {
        let res = CLIENT
            .post(&url)
            .multipart(form())
            .send()
            .await
            .map_err(|e| {
                tracing::error!(error = %e, "servizio PDF non raggiungibile");
                AppError::PdfUnavailable
            })?;
        // ogni tanto Gotenberg riavvia Chromium e rifiuta subito chi arriva in quel momento
        if res.status() != StatusCode::INTERNAL_SERVER_ERROR || attempt == 3 {
            break res;
        }
        tokio::time::sleep(Duration::from_secs(attempt)).await;
        attempt += 1;
    };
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn riprova_mentre_il_servizio_si_riavvia() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        tokio::spawn(async move {
            for reply in ["500 Internal Server Error", "200 OK"] {
                let (mut conn, _) = server.accept().await.unwrap();
                let mut seen = Vec::new();
                // il modulo finisce col separatore di chiusura
                while !seen.ends_with(b"--\r\n") {
                    conn.read_buf(&mut seen).await.unwrap();
                }
                let answer = format!(
                    "HTTP/1.1 {reply}\r\ncontent-length: 4\r\nconnection: close\r\n\r\n%PDF"
                );
                conn.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        let pdf = render(Some(&url), "<p>prova</p>".into(), Paper::A4, false).await;
        assert_eq!(pdf.unwrap(), b"%PDF");
    }
}
