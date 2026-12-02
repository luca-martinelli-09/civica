//! Il file di un documento della persona: un certificato, un documento d'identità, un modulo
//! firmato. Uno per documento (un nuovo caricamento sostituisce il precedente), fino a 10 MB, solo
//! PDF e immagini riconosciuti dai primi byte, non dal nome o dall'intestazione. I tipi di documento
//! «particolari» (art. 9) tengono i byte cifrati con la chiave dell'ente: per leggerli serve il
//! permesso `health_data.read` e ogni lettura resta nell'audit. Il back-office carica e legge con i
//! permessi della persona; dal portale la famiglia carica e legge i documenti propri e dei figli,
//! ma non sostituisce un documento già verificato.

use crate::State;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::permissions::{HEALTH_DATA_READ, PERSON_READ, PERSON_WRITE};

/// Dimensione massima di un file.
pub const MAX_BYTES: usize = 10 << 20;
const CONTEXT: &str = "person_document.file";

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

fn invalid(why: &str) -> AppError {
    AppError::FileInvalid(why.into())
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct FileQuery {
    /// Nome del file, come l'ha scelto chi carica.
    pub name: String,
}

/// Persona e classe di riservatezza del documento.
async fn document(conn: &mut PgConnection, id: Uuid) -> Result<(Uuid, String, String), AppError> {
    sqlx::query_as(
        "select d.person_id, t.privacy_class, d.status from person_document d
         join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
         where d.id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)
}

/// Salva (o sostituisce) il file del documento.
async fn store(
    conn: &mut PgConnection,
    state: &AppState,
    current: &CurrentAccount,
    id: Uuid,
    special: bool,
    name: &str,
    body: &[u8],
) -> Result<(), AppError> {
    if body.is_empty() || body.len() > MAX_BYTES {
        return Err(invalid("file vuoto o oltre 10 MB"));
    }
    let kind = sniff(body).ok_or_else(|| invalid("solo PDF, JPEG, PNG, WebP o HEIC"))?;
    let name: String = name.trim().chars().take(200).collect();
    if name.is_empty() {
        return Err(invalid("nome del file"));
    }
    let sha: String = Sha256::digest(body)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let data = if special {
        crypto::encrypt(conn, &state.master_key, current.tenant.id, CONTEXT, body).await?
    } else {
        body.to_vec()
    };
    sqlx::query(
        "insert into person_document_file (person_document_id, file_name, content_type, size_bytes, sha256, encrypted, data, uploaded_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8)
         on conflict (tenant_id, person_document_id) do update set file_name = excluded.file_name,
             content_type = excluded.content_type, size_bytes = excluded.size_bytes, sha256 = excluded.sha256,
             encrypted = excluded.encrypted, data = excluded.data,
             uploaded_by_account_id = excluded.uploaded_by_account_id, created_at = now()",
    )
    .bind(id)
    .bind(&name)
    .bind(kind)
    .bind(body.len() as i32)
    .bind(&sha)
    .bind(special)
    .bind(data)
    .bind(current.id)
    .execute(&mut *conn)
    .await?;
    events::emit(
        conn,
        "person_document.file_uploaded",
        "person_document",
        id,
        json!({"content_type": kind, "size_bytes": body.len(), "sha256": sha}),
    )
    .await?;
    Ok(())
}

/// Il file da mostrare: decifrato se serve, con la lettura dei particolari nell'audit.
async fn load(
    conn: &mut PgConnection,
    state: &AppState,
    current: &CurrentAccount,
    id: Uuid,
    person: Uuid,
) -> Result<Response, AppError> {
    let (name, kind, encrypted, data): (String, String, bool, Vec<u8>) = sqlx::query_as(
        "select file_name, content_type, encrypted, data from person_document_file where person_document_id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let data = if encrypted {
        sqlx::query(
            "insert into audit_log (account_id, action, entity, entity_id, after) values ($1, 'read', 'person', $2, $3)",
        )
        .bind(current.id)
        .bind(person)
        .bind(json!({"person_document_file": id}))
        .execute(&mut *conn)
        .await?;
        crypto::decrypt(conn, &state.master_key, current.tenant.id, CONTEXT, &data).await?
    } else {
        data
    };
    // il nome va in un'intestazione: solo caratteri sicuri
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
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

/// Carica il file di un documento (il file nel corpo). Permesso `person.write`.
#[utoipa::path(put, path = "/documents/{id}/file", tag = "persons", params(("id" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn upload(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let (_, class, _) = document(&mut tx, id).await?;
    store(
        &mut tx,
        &state,
        &current,
        id,
        class == "special",
        &q.name,
        &body,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Il file di un documento, da vedere nel browser. Permesso `person.read` (e `health_data.read`
/// per i documenti particolari, con la lettura nell'audit).
#[utoipa::path(get, path = "/documents/{id}/file", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let (person, class, _) = document(&mut tx, id).await?;
    if class == "special" {
        current.require(&mut tx, HEALTH_DATA_READ).await?;
    }
    let res = load(&mut tx, &state, &current, id, person).await?;
    tx.commit().await?;
    Ok(res)
}

/// Il documento è di una persona della famiglia di chi accede.
async fn family_document(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    person: Uuid,
    id: Uuid,
) -> Result<String, AppError> {
    crate::portal::visible(conn, current.person_id, person).await?;
    let (owner, _, status) = document(conn, id).await?;
    if owner != person {
        return Err(AppError::NotFound);
    }
    Ok(status)
}

/// Dal portale: carica il file di un documento proprio o di un figlio, finché non è verificato.
#[utoipa::path(put, path = "/portal/people/{person}/documents/{id}/file", tag = "portal",
    params(("person" = Uuid, Path), ("id" = Uuid, Path), FileQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`document.file_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn portal_upload(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path((person, id)): Path<(Uuid, Uuid)>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let status = family_document(&mut tx, &current, person, id).await?;
    if status == "verified" {
        return Err(invalid(
            "documento già verificato: per cambiarlo registrane uno nuovo",
        ));
    }
    let (_, class, _) = document(&mut tx, id).await?;
    store(
        &mut tx,
        &state,
        &current,
        id,
        class == "special",
        &q.name,
        &body,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Dal portale: il file di un documento proprio o di un figlio.
#[utoipa::path(get, path = "/portal/people/{person}/documents/{id}/file", tag = "portal",
    params(("person" = Uuid, Path), ("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn portal_download(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path((person, id)): Path<(Uuid, Uuid)>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    family_document(&mut tx, &current, person, id).await?;
    let res = load(&mut tx, &state, &current, id, person).await?;
    tx.commit().await?;
    Ok(res)
}

/// Le rotte dei file, col limite del corpo alzato per loro sole.
pub fn routes() -> crate::routes::Api {
    use crate::routes::routes;
    crate::routes::Api::new()
        .routes(routes!(upload, download))
        .routes(routes!(portal_upload, portal_download))
        .body_limit(MAX_BYTES + (64 << 10))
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
