//! La preparazione della verifica in due passaggi dell'operatore (sessione `setup`): il segreto da
//! registrare nell'app, lo stesso finché non è confermato.

use laravel::http::Json;
use laravel::prelude::Inject;
use totp_rs::Secret;

use crate::AppState;
use crate::actions::two_factor::totp;
use crate::auth::OperatorSession;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_sessions::OperatorStage;
use crate::http::handlers::platform_two_factor::{CONTEXT, ISSUER, load};
use crate::http::handlers::two_factor::TwoFactorSetup;

/// Il segreto da registrare nell'app (sessione `setup`): lo stesso finché non è confermato.
#[utoipa::path(get, path = "/platform/2fa/setup", tag = "platform",
    responses((status = 200, body = TwoFactorSetup), (status = 401, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`auth.two_factor_already_enabled`")))]
pub async fn show(
    state: Inject<AppState>,
    session: OperatorSession,
) -> laravel::Result<Json<TwoFactorSetup>> {
    let (secret_enc, confirmed) = load(session.operator_id).await?;
    if confirmed || session.stage != OperatorStage::Setup.as_str() {
        return Err(AppError::TwoFactorAlreadyEnabled.into());
    }
    let secret = match secret_enc {
        Some(enc) => {
            crypto::decrypt_platform(&state.master_key, CONTEXT, session.operator_id, &enc)?
        }
        None => {
            let secret = Secret::generate_secret()
                .to_bytes()
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let enc =
                crypto::encrypt_platform(&state.master_key, CONTEXT, session.operator_id, &secret);
            crate::actions::data::platform_two_factor::store_secret(session.operator_id, enc)
                .await?;
            secret
        }
    };
    let totp = totp(secret, ISSUER, &session.email)?;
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
