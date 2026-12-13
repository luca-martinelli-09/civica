//! La verifica in due passaggi dell'account: stato, preparazione, attivazione, disattivazione e
//! secondo passaggio dell'accesso. Le regole dei codici sono in `actions::two_factor`.

use laravel::http::Json;
use serde::Serialize;

use crate::actions::two_factor::{is_mandatory, load};
use crate::auth::CurrentAccount;

#[derive(Serialize, utoipa::ToSchema)]
pub struct TwoFactorStatus {
    pub enabled: bool,
    /// L'account ha un ruolo e l'ente la chiede: non si può disattivare.
    pub mandatory: bool,
    pub recovery_codes_left: i64,
}

/// Stato della verifica in due passaggi dell'account.
#[utoipa::path(get, path = "/auth/2fa", tag = "2fa", security(("session" = [])),
    responses((status = 200, body = TwoFactorStatus)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<TwoFactorStatus>> {
    let account = load(current.id).await?;
    let left = crate::actions::data::two_factor::recovery_codes_left(current.id).await?;
    let mandatory = is_mandatory(&current).await?;
    Ok(Json(TwoFactorStatus {
        enabled: account.totp_enabled_at.is_some(),
        mandatory,
        recovery_codes_left: left as i64,
    }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TwoFactorSetup {
    /// Segreto in base32, da inserire a mano se il codice QR non si può leggere.
    pub secret: String,
    pub otpauth_url: String,
    /// Codice QR in SVG dell'indirizzo `otpauth://`.
    pub qr_svg: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CodeRequest {
    /// Codice di 6 cifre dell'app, oppure un codice di recupero.
    pub code: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RecoveryCodes {
    /// Mostrati una sola volta: ognuno vale per un accesso se si perde il telefono.
    pub recovery_codes: Vec<String>,
}
