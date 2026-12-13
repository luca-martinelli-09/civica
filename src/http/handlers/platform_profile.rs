//! Il profilo dell'operatore della console: nome ed email, password (con quella attuale, poi le
//! altre sessioni si chiudono), verifica in due passaggi (nuovi codici di recupero con un codice
//! dell'app) e le sessioni aperte, da chiudere una a una o tutte tranne questa.

use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_operators::{MIN_PASSWORD, OperatorInput, change, checked};
use crate::http::handlers::platform_two_factor::{check_code, load, new_codes};
use crate::http::handlers::two_factor::{CodeRequest, RecoveryCodes};
use crate::sql::Fetch as _;

/// Tentativi di password attuale o codice dal profilo, per operatore, in 15 minuti.
async fn count_attempt(operator: &Operator) -> Result<(), AppError> {
    if crate::guard::hit(&format!("operator-profile|{}", operator.id), 900).await? > 10 {
        return Err(AppError::TooManyAttempts);
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OperatorSessionRow {
    pub id: Uuid,
    /// `setup`, `challenge`, `active`.
    pub stage: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    /// La sessione di questa richiesta.
    pub current: bool,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub expires_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OperatorProfile {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub two_factor: bool,
    /// Codici di recupero ancora da usare.
    pub recovery_codes_left: i32,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_login_at: Option<DateTime<Utc>>,
    #[sqlx(skip)]
    pub sessions: Vec<OperatorSessionRow>,
}

/// Il profilo dell'operatore, con le sessioni ancora aperte.
#[utoipa::path(get, path = "/platform/profile", tag = "platform",
    responses((status = 200, body = OperatorProfile), (status = 401, body = ErrorBody)))]
pub async fn show(operator: Operator) -> laravel::Result<Json<OperatorProfile>> {
    // SQL: la verifica e i codici rimasti calcolati, le date chrono del contratto
    let mut profile: OperatorProfile = crate::sql::query(
        "select id, name, email, totp_confirmed_at is not null as two_factor,
                jsonb_array_length(recovery_code_hashes) as recovery_codes_left, last_login_at
         from platform.operator where id = $1",
    )
    .bind(operator.id)
    .one()
    .await?;
    profile.sessions = crate::sql::query(
        "select id, stage, ip, user_agent, id = $2 as current, created_at, expires_at
         from platform.operator_session where operator_id = $1 and expires_at > now()
         order by created_at desc",
    )
    .bind(operator.id)
    .bind(operator.session_id)
    .all()
    .await?;
    Ok(Json(profile))
}

/// Cambia nome ed email dell'operatore.
#[utoipa::path(put, path = "/platform/profile", tag = "platform", request_body = OperatorInput,
    responses((status = 204), (status = 400, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.email_taken`")))]
pub async fn update(
    operator: Operator,
    Valid(o): Valid<OperatorInput>,
) -> laravel::Result<NoContent> {
    let (name, email) = checked(&o, Some(operator.id)).await?;
    change(&operator, operator.id, &name, &email, "profile.update").await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PasswordChange {
    pub current_password: String,
    /// Almeno 12 caratteri.
    pub password: String,
}

/// Cambia la password con quella attuale; le altre sessioni si chiudono.
#[utoipa::path(post, path = "/platform/profile/password", tag = "platform", request_body = PasswordChange,
    responses((status = 204),
              (status = 400, body = ErrorBody, description = "`console.wrong_password`, `auth.password_too_short`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn password(
    operator: Operator,
    Valid(p): Valid<PasswordChange>,
) -> laravel::Result<NoContent> {
    count_attempt(&operator).await?;
    let hash: Option<String> = db::table("platform.operator")
        .filter(col("id").eq(operator.id))
        .value("password_hash")
        .await?
        .flatten();
    if crate::auth::check_password(&p.current_password, hash.as_deref()).await
        == crate::auth::Checked::Wrong
        || hash.is_none()
    {
        return Err(AppError::ConsoleWrongPassword.into());
    }
    if p.password.len() > crate::actions::accounts::MAX_PASSWORD_BYTES {
        return Err(AppError::PasswordTooLong.into());
    }
    if !(MIN_PASSWORD..=200).contains(&p.password.chars().count()) {
        return Err(AppError::PasswordTooShort.into());
    }
    let new = crate::auth::hash_password(&p.password).await?;
    crate::sql::savepoint(async || -> Result<(), AppError> {
        db::table("platform.operator")
            .filter(col("id").eq(operator.id))
            .update(values! { password_hash: &new })
            .await?;
        let closed = db::table("platform.operator_session")
            .filter(col("operator_id").eq(operator.id) & col("id").ne(operator.session_id))
            .delete()
            .await?;
        record(
            &operator,
            "profile.password",
            Some(("operator", operator.id)),
            json!({ "sessions_closed": closed }),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}

/// Nuovi codici di recupero, con un codice dell'app: i vecchi non valgono più. Mostrati una volta.
#[utoipa::path(post, path = "/platform/profile/recovery-codes", tag = "platform", request_body = CodeRequest,
    responses((status = 200, body = RecoveryCodes),
              (status = 400, body = ErrorBody, description = "`auth.invalid_code`"),
              (status = 429, body = ErrorBody, description = "`auth.too_many_attempts`")))]
pub async fn recovery_codes(
    state: Inject<AppState>,
    operator: Operator,
    Valid(req): Valid<CodeRequest>,
) -> laravel::Result<Json<RecoveryCodes>> {
    count_attempt(&operator).await?;
    let (Some(secret), true) = load(operator.id).await? else {
        return Err(AppError::InvalidCode.into());
    };
    if !check_code(
        &state,
        (operator.id, &operator.email),
        &secret,
        &req.code,
        false,
    )
    .await?
    {
        return Err(AppError::InvalidCode.into());
    }
    let (codes, hashes) = new_codes();
    crate::sql::savepoint(async || -> Result<(), AppError> {
        // SQL: array jsonb dei codici, tabella della piattaforma
        crate::sql::query("update platform.operator set recovery_code_hashes = $2 where id = $1")
            .bind(operator.id)
            .bind(crate::sql::Jsonb(&hashes))
            .exec()
            .await?;
        record(
            &operator,
            "profile.recovery_codes",
            Some(("operator", operator.id)),
            json!({}),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(Json(RecoveryCodes {
        recovery_codes: codes,
    }))
}

/// Chiude una sessione dell'operatore (non questa: per questa c'è «Esci»).
#[utoipa::path(delete, path = "/platform/profile/sessions/{session}", tag = "platform",
    params(("session" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.self`")))]
pub async fn destroy_session(
    operator: Operator,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    if id == operator.session_id {
        return Err(AppError::ConsoleSelf.into());
    }
    let done = db::table("platform.operator_session")
        .filter(col("id").eq(id) & col("operator_id").eq(operator.id))
        .delete()
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    record(
        &operator,
        "session.revoke",
        Some(("session", id)),
        json!({}),
    )
    .await?;
    Ok(NoContent)
}

/// Chiude tutte le altre sessioni dell'operatore.
#[utoipa::path(delete, path = "/platform/profile/sessions", tag = "platform",
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn destroy_other_sessions(operator: Operator) -> laravel::Result<NoContent> {
    let closed = db::table("platform.operator_session")
        .filter(col("operator_id").eq(operator.id) & col("id").ne(operator.session_id))
        .delete()
        .await?;
    record(
        &operator,
        "session.revoke_others",
        None,
        json!({ "sessions_closed": closed }),
    )
    .await?;
    Ok(NoContent)
}
