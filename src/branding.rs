//! Identità visiva per entità giuridica (analisi §20.3): logo e colori della carta intestata.
//! I colori passano un controllo di contrasto sulla carta bianca; il logo si salva per impronta,
//! così un documento emesso ritrova sempre quello con cui è nato.

use crate::State;
use axum::Json;
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

const MAX_LOGO: usize = 512 * 1024;
/// Contrasto minimo sul bianco per filetti e titoli (WCAG 2.1, elementi grafici e testo grande).
const MIN_CONTRAST: f64 = 3.0;
const INK: &str = "#1f1d1a";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Branding {
    pub legal_entity_id: Uuid,
    pub name: String,
    /// Logo come `data:` URL, se c'è.
    pub logo: Option<String>,
    /// Firme del presidente e del segretario come `data:` URL, se ci sono.
    pub president_signature: Option<String>,
    pub secretary_signature: Option<String>,
    pub primary_color: String,
    pub secondary_color: String,
    /// Contrasto del colore principale sulla carta bianca (almeno 3).
    #[sqlx(skip)]
    pub primary_contrast: f64,
    /// Colore del testo scritto sopra il colore principale: bianco o inchiostro, il più leggibile.
    #[sqlx(skip)]
    pub text_on_primary: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ColorsInput {
    /// `#rrggbb`.
    pub primary_color: String,
    pub secondary_color: String,
}

pub(crate) fn rgb(hex: &str) -> Option<[f64; 3]> {
    let hex = hex.strip_prefix('#').filter(|h| h.len() == 6)?;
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

/// Il testo più leggibile sopra un colore: bianco o inchiostro.
pub fn text_on(color: &str) -> &'static str {
    if contrast(color, "#ffffff") >= contrast(color, INK) {
        "#ffffff"
    } else {
        INK
    }
}

fn with_contrast(mut b: Branding) -> Branding {
    b.primary_contrast = contrast(&b.primary_color, "#ffffff");
    b.text_on_primary = if contrast(&b.primary_color, "#ffffff") >= contrast(&b.primary_color, INK)
    {
        "#ffffff".into()
    } else {
        INK.into()
    };
    b
}

/// Il logo di un'impronta come `data:` URL, per incorporarlo nella pagina del PDF.
pub async fn logo_url(conn: &mut PgConnection, sha256: &str) -> Result<Option<String>, AppError> {
    let row: Option<(String, Vec<u8>)> =
        sqlx::query_as("select content_type, content_bytes from brand_asset where sha256 = $1")
            .bind(sha256)
            .fetch_optional(conn)
            .await?;
    Ok(row.map(|(kind, bytes)| format!("data:{kind};base64,{}", STANDARD.encode(bytes))))
}

/// Identità visiva di ogni entità giuridica, con i valori predefiniti dove manca.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/branding", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Branding>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Branding>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows: Vec<Branding> = sqlx::query_as(
        "select e.id as legal_entity_id, e.name,
                'data:' || a.content_type || ';base64,' || translate(encode(a.content_bytes, 'base64'), E'\\n', '') as logo,
                'data:' || ps.content_type || ';base64,' || translate(encode(ps.content_bytes, 'base64'), E'\\n', '') as president_signature,
                'data:' || ss.content_type || ';base64,' || translate(encode(ss.content_bytes, 'base64'), E'\\n', '') as secretary_signature,
                coalesce(b.primary_color, '#1f1d1a') as primary_color,
                coalesce(b.secondary_color, '#6b655c') as secondary_color
         from legal_entity e
         left join branding b on b.tenant_id = e.tenant_id and b.legal_entity_id = e.id
         left join brand_asset a on a.tenant_id = b.tenant_id and a.sha256 = b.logo_sha256
         left join brand_asset ps on ps.tenant_id = b.tenant_id and ps.sha256 = b.president_signature_sha256
         left join brand_asset ss on ss.tenant_id = b.tenant_id and ss.sha256 = b.secretary_signature_sha256
         order by e.name",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows.into_iter().map(with_contrast).collect()))
}

async fn entity_exists(conn: &mut PgConnection, id: Uuid) -> Result<(), AppError> {
    let found: bool =
        sqlx::query_scalar("select exists (select 1 from legal_entity where id = $1)")
            .bind(id)
            .fetch_one(conn)
            .await?;
    found.then_some(()).ok_or(AppError::NotFound)
}

/// Colori dell'entità. Il principale deve avere contrasto almeno 3 sulla carta bianca.
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{id}/branding", tag = "structure", params(("id" = Uuid, Path)),
    request_body = ColorsInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`branding.color_invalid`, `branding.contrast_low`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_colors(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<ColorsInput>,
) -> Result<StatusCode, AppError> {
    let primary = c.primary_color.trim().to_lowercase();
    let secondary = c.secondary_color.trim().to_lowercase();
    if rgb(&primary).is_none() || rgb(&secondary).is_none() {
        return Err(AppError::ColorInvalid);
    }
    if contrast(&primary, "#ffffff") < MIN_CONTRAST {
        return Err(AppError::ContrastLow);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    entity_exists(&mut tx, id).await?;
    sqlx::query(
        "insert into branding (legal_entity_id, primary_color, secondary_color) values ($1, $2, $3)
         on conflict (tenant_id, legal_entity_id)
         do update set primary_color = excluded.primary_color, secondary_color = excluded.secondary_color, updated_at = now()",
    )
    .bind(id)
    .bind(primary)
    .bind(secondary)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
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

/// Carica il logo dell'entità (PNG, JPEG, WebP o SVG, al massimo 512 KB): il corpo è il file.
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{id}/branding/logo", tag = "structure", params(("id" = Uuid, Path)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`branding.logo_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_logo(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    entity_exists(&mut tx, id).await?;
    let sha = store_image(&mut tx, &body).await?;
    sqlx::query(
        "insert into branding (legal_entity_id, logo_sha256) values ($1, $2)
         on conflict (tenant_id, legal_entity_id) do update set logo_sha256 = excluded.logo_sha256, updated_at = now()",
    )
    .bind(id)
    .bind(&sha)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Salva un'immagine per impronta (PNG, JPEG, WebP o SVG, al massimo 512 KB).
async fn store_image(conn: &mut PgConnection, body: &[u8]) -> Result<String, AppError> {
    if body.is_empty() || body.len() > MAX_LOGO {
        return Err(AppError::LogoInvalid);
    }
    let kind = image_type(body).ok_or(AppError::LogoInvalid)?;
    let sha: String = Sha256::digest(body)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    sqlx::query(
        "insert into brand_asset (sha256, content_type, content_bytes) values ($1, $2, $3) on conflict do nothing",
    )
    .bind(&sha)
    .bind(kind)
    .bind(body)
    .execute(conn)
    .await?;
    Ok(sha)
}

/// La colonna della firma di una carica: solo presidente e segretario.
fn signature_column(role: &str) -> Result<&'static str, AppError> {
    match role {
        "president" => Ok("president_signature_sha256"),
        "secretary" => Ok("secretary_signature_sha256"),
        _ => Err(AppError::NotFound),
    }
}

/// Carica la firma del presidente o del segretario dell'entità (un'immagine come il logo, meglio un
/// PNG trasparente): nei modelli è `{{ president_signature }}` o `{{ secretary_signature }}`.
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{id}/branding/signatures/{role}", tag = "structure",
    params(("id" = Uuid, Path), ("role" = String, Path, description = "`president` o `secretary`")),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`branding.logo_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_signature(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path((id, role)): Path<(Uuid, String)>,
    body: Bytes,
) -> Result<StatusCode, AppError> {
    let column = signature_column(&role)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    entity_exists(&mut tx, id).await?;
    let sha = store_image(&mut tx, &body).await?;
    // `column` viene da `signature_column`, mai dall'esterno
    sqlx::query(&format!(
        "insert into branding (legal_entity_id, {column}) values ($1, $2)
         on conflict (tenant_id, legal_entity_id) do update set {column} = excluded.{column}, updated_at = now()"
    ))
    .bind(id)
    .bind(&sha)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Toglie una firma; i documenti già emessi la conservano. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{id}/branding/signatures/{role}", tag = "structure",
    params(("id" = Uuid, Path), ("role" = String, Path)), security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 404, body = ErrorBody)))]
pub async fn remove_signature(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path((id, role)): Path<(Uuid, String)>,
) -> Result<StatusCode, AppError> {
    let column = signature_column(&role)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    sqlx::query(&format!(
        "update branding set {column} = null, updated_at = now() where legal_entity_id = $1"
    ))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Toglie il logo dall'entità; i documenti già emessi lo conservano. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{id}/branding/logo", tag = "structure", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204, description = "Tolto")))]
pub async fn remove_logo(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    sqlx::query(
        "update branding set logo_sha256 = null, updated_at = now() where legal_entity_id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrasto_wcag() {
        assert_eq!(contrast("#000000", "#ffffff"), 21.0);
        assert_eq!(contrast("#ffffff", "#ffffff"), 1.0);
        assert!(contrast("#767676", "#ffffff") >= 4.5);
        assert!(
            contrast("#f5d000", "#ffffff") < MIN_CONTRAST,
            "giallo su bianco non si legge"
        );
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
