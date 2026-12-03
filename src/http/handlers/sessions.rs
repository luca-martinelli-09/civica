//! Accesso per ente con email e password, e uscita: la sessione di Laravel nel cookie HttpOnly.

use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use laravel::auth::Auth;
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::{Checked, CurrentAccount, check_password, hash_password};
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;

/// Dopo `MAX_FAILURES` accessi falliti per la stessa email, stop per `LOCKOUT_MINUTES`.
const MAX_FAILURES: u64 = 5;
const LOCKOUT_MINUTES: i32 = 15;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// Accesso con email e password nell'ente del dominio; imposta il cookie di sessione.
#[utoipa::path(post, path = "/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 204, description = "Accesso riuscito"),
              (status = 202, body = SecondStep, description = "Password giusta: serve il codice della verifica in due passaggi"),
              (status = 401, body = ErrorBody, description = "`auth.invalid_credentials`"),
              (status = 404, body = ErrorBody, description = "`tenant.not_found`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`: troppi accessi falliti con questa email, riprovare tra 15 minuti")))]
pub async fn store(
    tenant: Tenant,
    auth: Auth<crate::models::Account>,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Json(req): Json<LoginRequest>,
) -> laravel::Result<LoginOutcome> {
    let email = req.email.trim().to_lowercase();
    let minutes = LOCKOUT_MINUTES;
    let failures = db::table("login_attempt")
        .filter(
            col("email").eq(&email)
                & db::raw!("at > now() - make_interval(mins => {minutes}::int)"),
        )
        .count()
        .await?;
    if failures >= MAX_FAILURES {
        return Err(AppError::TooManyAttempts.into());
    }

    let account: Option<(Uuid, Option<String>, String)> = db::table("account")
        .select(["id", "password_hash", "status"])
        .filter(db::raw!("lower(email) = {email}"))
        .first()
        .await?;

    let hash = account.as_ref().and_then(|(_, hash, _)| hash.as_deref());
    let checked = check_password(&req.password, hash).await;

    let account_id = match account {
        Some((id, Some(_), status)) if checked != Checked::Wrong && status == "active" => id,
        _ => {
            // il tentativo fallito resta anche se la risposta è un errore: fuori dalla richiesta
            crate::tenancy::run(tenant.id, async || {
                db::table("login_attempt")
                    .insert(values! { email: &email })
                    .await
            })
            .await?;
            return Err(AppError::InvalidCredentials.into());
        }
    };
    if checked == Checked::Rehash {
        db::table("account")
            .filter(col("id").eq(account_id))
            .update(values! { password_hash: hash_password(&req.password).await? })
            .await?;
    }
    let two_factor = crate::models::Account::find_or_fail(account_id)
        .await?
        .totp_enabled_at
        .is_some();
    if two_factor {
        // password giusta: i tentativi falliti restano finché non arriva anche il codice
        let challenge = crate::actions::two_factor::start_challenge(account_id).await?;
        return Ok(LoginOutcome::SecondStep(SecondStep { challenge }));
    }
    db::table("login_attempt")
        .filter(col("email").eq(&email))
        .delete()
        .await?;
    crate::auth::log_in(&auth, account_id).await?;
    Ok(LoginOutcome::Session(jar))
}

/// Dopo la password serve il codice della verifica in due passaggi (`/auth/2fa/verify`).
#[derive(Serialize, utoipa::ToSchema)]
pub struct SecondStep {
    /// Valido 5 minuti, da mandare con il codice.
    pub challenge: String,
}

/// L'esito di un accesso: la sessione aperta, o il secondo passaggio da fare (202).
pub enum LoginOutcome {
    Session(CookieJar),
    SecondStep(SecondStep),
}

impl laravel::http::IntoResponse for LoginOutcome {
    fn into_response(self) -> laravel::http::Response {
        match self {
            Self::Session(jar) => laravel::http::Response::from_http(
                axum::response::IntoResponse::into_response((jar, StatusCode::NO_CONTENT)),
            ),
            Self::SecondStep(body) => Json(body).into_response().with_status(StatusCode::ACCEPTED),
        }
    }
}

/// Chiude la sessione corrente.
#[utoipa::path(post, path = "/auth/logout", tag = "auth", security(("session" = [])),
    responses((status = 204, description = "Sessione chiusa"),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn destroy(
    _account: CurrentAccount,
    auth: Auth<crate::models::Account>,
) -> laravel::Result<NoContent> {
    auth.logout().await?;
    Ok(NoContent)
}
