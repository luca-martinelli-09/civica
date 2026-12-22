//! L'aspetto della tessera in Google Wallet, per entità giuridica. L'emittente proprio in
//! `wallet_pass_issuers`, l'immagine grande in `wallet_pass_heroes`; la logica in
//! `actions::google_wallet`.

use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use serde::Serialize;

use crate::AppState;
use crate::actions::google_wallet::{self, Design};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::Valid;
use crate::models::{LegalEntity, MembershipPolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct WalletPass {
    pub design: Design,
    /// L'impronta dell'immagine grande, se c'è (`/site/wallet-images/{sha}`).
    pub hero: Option<String>,
    /// L'ID dell'emittente proprio dell'entità; assente = quello della piattaforma.
    pub issuer_id: Option<String>,
    /// L'account di servizio dell'emittente proprio.
    pub account_email: Option<String>,
    /// La piattaforma ha un suo emittente.
    pub platform_issuer: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct WalletPassInput {
    pub design: Design,
}

pub(crate) async fn current(state: &AppState, entity: uuid::Uuid) -> laravel::Result<WalletPass> {
    let saved = google_wallet::saved(entity).await?;
    Ok(WalletPass {
        design: saved.design,
        hero: saved.hero_sha256,
        issuer_id: saved.issuer_id,
        account_email: saved.account_email,
        platform_issuer: state.google_wallet.is_some(),
    })
}

/// La tessera in Google Wallet dell'entità. Permesso `person.read`.
#[utoipa::path(get, path = "/legal-entities/{legal_entity}/wallet-pass", tag = "members",
    params(("legal_entity" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = WalletPass), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current_account: CurrentAccount,
    entity: LegalEntity,
) -> laravel::Result<Json<WalletPass>> {
    current_account
        .authorize(MembershipPolicy::view_any, ())
        .await?;
    Ok(Json(current(&state, entity.id).await?))
}

/// Salva l'aspetto della tessera in Google Wallet: chi l'ha già salvata lo vede alla prossima
/// apertura del link. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/wallet-pass", tag = "members",
    params(("legal_entity" = Uuid, Path)), request_body = WalletPassInput, security(("session" = [])),
    responses((status = 200, body = WalletPass),
              (status = 400, body = ErrorBody, description = "`wallet.invalid` (con `detail`)"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current_account: CurrentAccount,
    entity: LegalEntity,
    Valid(input): Valid<WalletPassInput>,
) -> laravel::Result<Json<WalletPass>> {
    current_account
        .authorize(MembershipPolicy::manage, ())
        .await?;
    google_wallet::save_design(entity.id, &input.design).await?;
    Ok(Json(current(&state, entity.id).await?))
}
