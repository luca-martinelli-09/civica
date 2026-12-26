//! La tessera di una persona della famiglia in Google Wallet.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

#[derive(Serialize, utoipa::ToSchema)]
pub struct WalletLink {
    /// Il link «Salva in Google Wallet».
    pub url: String,
}

/// Il link per salvare la tessera in Google Wallet, con l'aspetto scelto dall'entità. Riaperto,
/// aggiorna la tessera già salvata. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards/{code}/google-wallet", tag = "portal",
    params(("person" = Uuid, Path), ("code" = String, Path)), security(("session" = [])),
    responses((status = 200, body = WalletLink), (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`wallet.unavailable`: nessun emittente")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params((id, code)): Params<(Uuid, String)>,
) -> laravel::Result<Json<WalletLink>> {
    visible(current.person_id, id).await?;
    // ogni link chiama Google con la connessione al database aperta
    crate::guard::at_most(&format!("card-wallet|{}", current.id), 600, 20).await?;
    let _turn = crate::guard::slow_turn()?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let url =
        crate::actions::google_wallet::card_link(&state, current.tenant.id, id, &code, &origin)
            .await?
            .ok_or(AppError::NotFound)?;
    Ok(Json(WalletLink { url }))
}
