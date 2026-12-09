//! Il file di un documento della persona: un certificato, un documento d'identità, un modulo
//! firmato. Uno per documento (un nuovo caricamento sostituisce il precedente), fino a 10 MB, solo
//! PDF e immagini riconosciuti dai primi byte, non dal nome o dall'intestazione. I tipi di documento
//! «particolari» (art. 9) tengono i byte cifrati con la chiave dell'ente: per leggerli serve il
//! permesso `health_data.read` e ogni lettura resta nell'audit. Il back-office carica e legge con i
//! permessi della persona; dal portale la famiglia carica e legge i documenti propri e dei figli,
//! ma non sostituisce un documento già verificato.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use laravel::db::{self, values};
use serde_json::json;
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::events;
use crate::sql::Fetch as _;

/// Dimensione massima di un file.
pub const MAX_BYTES: usize = 10 << 20;

/// Il tipo del file dai primi byte: solo PDF e immagini.
pub(crate) fn sniff(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [b'%', b'P', b'D', b'F', ..] => Some("application/pdf"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        [
            _,
            _,
            _,
            _,
            b'f',
            b't',
            b'y',
            b'p',
            b'h',
            b'e',
            b'i',
            b'c' | b'x',
            ..,
        ]
        | [
            _,
            _,
            _,
            _,
            b'f',
            b't',
            b'y',
            b'p',
            b'm',
            b'i',
            b'f',
            b'1',
            ..,
        ] => Some("image/heic"),
        _ => None,
    }
}

pub(crate) fn invalid(why: &str) -> AppError {
    AppError::FileInvalid(why.into())
}

/// Il documento com'è registrato: di chi è, di che riservatezza, in che stato, se la famiglia lo vede e se ha un link.
#[derive(sqlx::FromRow)]
pub(crate) struct DocumentRef {
    pub person_id: Uuid,
    pub special: bool,
    pub status: String,
    // lo leggono i file del portale (passo successivo): togliere l'allow allora
    #[allow(dead_code)]
    pub portal_hidden: bool,
    pub has_link: bool,
}

pub(crate) async fn document(id: Uuid) -> Result<DocumentRef, AppError> {
    crate::sql::query(
        "select d.person_id, t.privacy_class = 'special' as special, d.status, d.portal_hidden,
                d.link_url is not null as has_link
         from person_document d
         join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
         where d.id = $1",
    )
    .bind(id)
    .optional()
    .await?
    .ok_or(AppError::NotFound)
}

/// Il nome per un'intestazione: solo caratteri sicuri.
pub(crate) fn safe_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Salva (o sostituisce) il file del documento.
pub(crate) async fn store(
    current: &CurrentAccount,
    id: Uuid,
    special: bool,
    name: &str,
    body: &[u8],
) -> Result<(), AppError> {
    let m = media::add(
        Collection::DocumentFile,
        id,
        name,
        body,
        None,
        special,
        Some(current.id),
    )
    .await?;
    events::emit(
        "person_document.file_uploaded",
        "person_document",
        id,
        json!({"content_type": m.content_type, "size_bytes": body.len(), "sha256": m.sha256}),
    )
    .await?;
    Ok(())
}

/// Il file da mostrare: decifrato se serve, con la lettura dei particolari nell'audit.
pub(crate) async fn load(
    current: &CurrentAccount,
    id: Uuid,
    person: Uuid,
) -> Result<Response, AppError> {
    let m = media::first(Collection::DocumentFile, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if m.encrypted {
        db::table("audit_log")
            .insert(values! {
                account_id: current.id,
                action: "read",
                entity: "person",
                entity_id: person,
                after: json!({"person_document_file": id}),
            })
            .await?;
    }
    let data = media::read(&m).await?;
    let (name, kind) = (m.file_name, m.content_type);
    let safe = safe_name(&name);
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{safe}\""),
            ),
            (header::CACHE_CONTROL, "private, no-store".into()),
        ],
        data,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_pdf_e_immagini() {
        assert_eq!(sniff(b"%PDF-1.7 ..."), Some("application/pdf"));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]), Some("image/jpeg"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n"), Some("image/png"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"\0\0\0\x18ftypheic\0\0"), Some("image/heic"));
        assert_eq!(sniff(b"<html><script>"), None);
        assert_eq!(sniff(b"<svg xmlns="), None);
        assert_eq!(sniff(b"PK\x03\x04"), None);
    }
}
