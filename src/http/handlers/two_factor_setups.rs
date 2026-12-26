//! La preparazione della verifica in due passaggi: un nuovo segreto, non ancora attivo.

use laravel::http::Json;
use laravel::prelude::Inject;
use totp_rs::Secret;

use crate::AppState;
use crate::actions::two_factor::{CONTEXT, load, totp};
use crate::auth::{CurrentAccount, RecentLogin};
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::two_factor::TwoFactorSetup;

/// Prepara un nuovo segreto (non ancora attivo: serve `/auth/2fa/activation` con un codice dell'app).
#[utoipa::path(post, path = "/auth/2fa/setup", tag = "2fa", security(("session" = [])),
    responses((status = 200, body = TwoFactorSetup),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    _recent: RecentLogin,
) -> laravel::Result<Json<TwoFactorSetup>> {
    let account = load(current.id).await?;
    if account.totp_enabled_at.is_some() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    let secret = Secret::generate_secret()
        .to_bytes()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let encrypted = crypto::encrypt(&state.master_key, current.tenant.id, CONTEXT, &secret).await?;
    crate::actions::data::two_factor::set_secret(current.id, encrypted).await?;
    let totp = totp(secret, &current.tenant.slug, &account.email)?;
    let otpauth_url = totp.get_url();
    let qr_svg = qrcode::QrCode::new(otpauth_url.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(200, 200)
        .build();
    Ok(Json(TwoFactorSetup {
        secret: totp.get_secret_base32(),
        otpauth_url,
        qr_svg,
    }))
}
