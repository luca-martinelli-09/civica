//! Accesso degli operatori della piattaforma alla console (cookie `psid`, solo su `/api/platform`).

use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use laravel::db::{self, col, values};
use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{OPERATOR_COOKIE as COOKIE, Operator, new_token, token_hash};
use crate::error::{AppError, ErrorBody};

/// Tentativi di accesso per email di operatore in 15 minuti.
const OPERATOR_ATTEMPTS: i32 = 10;
const OPERATOR_WINDOW_SECS: i32 = 900;
const SESSION_HOURS: i64 = 8;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OperatorLogin {
    pub email: String,
    pub password: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OperatorMe {
    pub name: String,
}

/// Accesso di un operatore della piattaforma.
#[utoipa::path(post, path = "/platform/login", tag = "platform", request_body = OperatorLogin,
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    jar: CookieJar,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Json(l): Json<OperatorLogin>,
) -> laravel::Result<(CookieJar, Json<OperatorMe>)> {
    // un operatore apre ogni ente: pochi tentativi per email, oltre al limite per IP (guard.rs)
    let key = format!("operator-login|{}", l.email.trim().to_lowercase());
    if crate::guard::hit(&key, OPERATOR_WINDOW_SECS).await? > OPERATOR_ATTEMPTS {
        return Err(AppError::TooManyAttempts.into());
    }
    let email = &l.email;
    let row: Option<(Uuid, String, String)> = db::table("platform.operator")
        .select(["id", "name", "password_hash"])
        .filter(db::raw!("email = lower(trim({email}))") & col("active").eq(true))
        .first()
        .await?;
    let hash = row.as_ref().map(|(_, _, hash)| hash.as_str());
    let checked = crate::auth::check_password(&l.password, hash).await;
    let Some((id, name, _)) = row.filter(|_| checked != crate::auth::Checked::Wrong) else {
        return Err(AppError::InvalidCredentials.into());
    };
    if checked == crate::auth::Checked::Rehash {
        db::table("platform.operator")
            .filter(col("id").eq(id))
            .update(values! { password_hash: crate::auth::hash_password(&l.password).await? })
            .await?;
    }
    let token = new_token();
    let hours = SESSION_HOURS;
    db::table("platform.operator_session")
        .insert(values! {
            operator_id: id,
            token_hash: token_hash(&token),
            expires_at: db::raw!("now() + make_interval(hours => {hours}::int)"),
        })
        .await?;
    let cookie = Cookie::build((COOKIE, token))
        .http_only(true)
        .secure(state.secure_cookies)
        .same_site(SameSite::Strict)
        .path("/api/platform")
        .max_age(time::Duration::hours(SESSION_HOURS))
        .build();
    Ok((jar.add(cookie), Json(OperatorMe { name })))
}

/// L'operatore della sessione.
#[utoipa::path(get, path = "/platform/me", tag = "platform",
    responses((status = 200, body = OperatorMe), (status = 401, body = ErrorBody)))]
pub async fn show(operator: Operator) -> Json<OperatorMe> {
    Json(OperatorMe {
        name: operator.name,
    })
}

/// Esce dalla console.
#[utoipa::path(post, path = "/platform/logout", tag = "platform", responses((status = 204)))]
pub async fn destroy(jar: CookieJar) -> laravel::Result<(CookieJar, StatusCode)> {
    if let Some(c) = jar.get(COOKIE) {
        db::table("platform.operator_session")
            .filter(col("token_hash").eq(token_hash(c.value())))
            .delete()
            .await?;
    }
    Ok((
        jar.remove(Cookie::build(COOKIE).path("/api/platform")),
        StatusCode::NO_CONTENT,
    ))
}
