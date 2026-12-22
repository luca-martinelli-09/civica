//! L'emittente Google Wallet proprio di un'entità, al posto di quello della piattaforma.

use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject};

use crate::AppState;
use crate::actions::google_wallet::{self, Issuer};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::Valid;
use crate::http::handlers::wallet_passes::{WalletPass, current};
use crate::models::{LegalEntity, MembershipPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct WalletIssuerInput {
    /// L'ID dell'emittente nella Google Pay & Wallet Console.
    pub issuer_id: String,
    /// Il file JSON della chiave dell'account di servizio, com'è.
    pub service_account: String,
}

/// Imposta l'emittente dell'entità; la chiave si salva cifrata. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/wallet-pass/issuer", tag = "members",
    params(("legal_entity" = Uuid, Path)), request_body = WalletIssuerInput, security(("session" = [])),
    responses((status = 200, body = WalletPass),
              (status = 400, body = ErrorBody, description = "`wallet.invalid` (con `detail`): ID o chiave non validi"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current_account: CurrentAccount,
    entity: LegalEntity,
    Valid(input): Valid<WalletIssuerInput>,
) -> laravel::Result<Json<WalletPass>> {
    current_account
        .authorize(MembershipPolicy::manage, ())
        .await?;
    let issuer = Issuer::parse(&input.issuer_id, &input.service_account)?;
    google_wallet::save_issuer(&state, current_account.tenant.id, entity.id, Some(&issuer)).await?;
    Ok(Json(current(&state, entity.id).await?))
}

/// Toglie l'emittente dell'entità: le tessere tornano a quello della piattaforma.
/// Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}/wallet-pass/issuer", tag = "members",
    params(("legal_entity" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    state: Inject<AppState>,
    current_account: CurrentAccount,
    entity: LegalEntity,
) -> laravel::Result<NoContent> {
    current_account
        .authorize(MembershipPolicy::manage, ())
        .await?;
    google_wallet::save_issuer(&state, current_account.tenant.id, entity.id, None).await?;
    Ok(NoContent)
}
