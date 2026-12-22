//! Le immagini della tessera in Google Wallet, che Google scarica da un indirizzo pubblico.

use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use laravel::prelude::Params;

use crate::error::{AppError, ErrorBody};

/// Il logo di un'entità o l'immagine grande del pass, per impronta: solo PNG e JPEG usati da un
/// pass. Pubblica.
#[utoipa::path(get, path = "/site/wallet-images/{sha}", tag = "domains", params(("sha" = String, Path)),
    responses((status = 200, description = "Immagine", content_type = "image/png"), (status = 404, body = ErrorBody)))]
pub async fn show(Params(sha): Params<String>) -> laravel::Result<Response> {
    let (kind, bytes) = crate::actions::google_wallet::public_image(&sha)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((
        [
            (CONTENT_TYPE, kind),
            // l'impronta non cambia mai contenuto
            (
                CACHE_CONTROL,
                "public, max-age=31536000, immutable".to_owned(),
            ),
        ],
        bytes,
    )
        .into_response())
}
