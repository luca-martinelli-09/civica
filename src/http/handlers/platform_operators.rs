//! Gli operatori della console: elenco, invito per email (link di 48 ore per scegliere la
//! password, poi la verifica in due passaggi al primo accesso), nome ed email, disattivazione,
//! azzeramento della verifica ed eliminazione. Nessuno agisce su sé stesso: così resta sempre
//! almeno un operatore attivo (`console::locked` evita le corse). L'eliminato resta come riga per
//! lo storico (sessioni, recuperi, registro), senza accesso e con l'email liberata.

use crate::http::Valid;
use axum::http::HeaderMap;
use axum_extra::extract::CookieJar;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::console::{locked, record, record_as};
use crate::auth::{Client, Operator, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::platform_sessions::{OperatorMe, OperatorStage, open_session};

/// Ore di validità dell'invito.
const INVITE_HOURS: i32 = 48;
/// Caratteri minimi della password di un operatore (come `operator-add`).
pub(crate) const MIN_PASSWORD: usize = 12;

pub use crate::actions::data::platform_operators::PlatformOperator;

/// Gli operatori (non gli eliminati), per nome.
#[utoipa::path(get, path = "/platform/operators", tag = "platform",
    responses((status = 200, body = Vec<PlatformOperator>), (status = 401, body = ErrorBody)))]
pub async fn index(operator: Operator) -> laravel::Result<Json<Vec<PlatformOperator>>> {
    let rows = crate::actions::data::platform_operators::list(operator.id).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OperatorInput {
    pub name: String,
    pub email: String,
}

/// Nome ed email controllati: l'email in minuscolo e di nessun altro operatore.
pub(crate) async fn checked(
    o: &OperatorInput,
    except: Option<Uuid>,
) -> Result<(String, String), AppError> {
    let name = o.name.trim().to_owned();
    let email = o.email.trim().to_lowercase();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(AppError::ConsoleInvalid("nome".into()));
    }
    if !email.contains('@') || email.len() < 5 || email.len() > 254 {
        return Err(AppError::ConsoleInvalid("email".into()));
    }
    let taken = crate::actions::data::platform_operators::email_taken(&email, except).await?;
    if taken {
        return Err(AppError::ConsoleEmailTaken);
    }
    Ok((name, email))
}

/// Un nuovo link d'invito (i precedenti smettono di valere) e l'email che lo porta.
async fn send_invite(
    state: &AppState,
    headers: &HeaderMap,
    id: Uuid,
    name: &str,
    email: &str,
) -> laravel::Result<()> {
    let token = new_token();
    crate::actions::data::platform_operators::replace_invite(id, token_hash(&token), INVITE_HOURS)
        .await?;
    let origin = crate::tenancy::origin(headers, state.secure_cookies);
    crate::jobs::SendPlatformEmail {
        recipient: email.to_owned(),
        template: "operator-invite".into(),
        locale: ui_locale(headers).into(),
        payload: json!({
            "name": name,
            "hours": INVITE_HOURS,
            "secret_link": format!("{origin}/console/invito?token={token}"),
        }),
    }
    .dispatch()
    .await?;
    Ok(())
}

/// La lingua in cui l'operatore usa la console (il cookie delle pagine): l'invito parte in quella.
fn ui_locale(headers: &HeaderMap) -> &'static str {
    let cookies = headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok());
    let chosen = cookies
        .flat_map(|c| c.split(';'))
        .filter_map(|c| c.trim().strip_prefix("PARAGLIDE_LOCALE="))
        .next();
    match chosen {
        Some("en") => "en",
        Some("de") => "de",
        _ => "it",
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedOperator {
    pub id: Uuid,
}

/// Invita un operatore: riceve per email il link (48 ore) per scegliere la password; al primo
/// accesso attiva la verifica in due passaggi.
#[utoipa::path(post, path = "/platform/operators", tag = "platform", request_body = OperatorInput,
    responses((status = 201, body = CreatedOperator), (status = 400, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.email_taken`")))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Valid(o): Valid<OperatorInput>,
) -> laravel::Result<Created<CreatedOperator>> {
    let (name, email) = checked(&o, None).await?;
    let id = crate::sql::savepoint(async || -> Result<Uuid, AppError> {
        let id = crate::actions::data::platform_operators::insert(&email, &name)
            .await
            .map_err(|e| match crate::sql::constraint(&e) {
                Some("operator_email_key") => AppError::ConsoleEmailTaken,
                _ => e.into(),
            })?;
        send_invite(&state, &headers, id, &name, &email).await?;
        record(
            &operator,
            "operator.invite",
            Some(("operator", id)),
            json!({ "name": name, "email": email }),
        )
        .await?;
        Ok(id)
    })
    .await?;
    Ok(Created(CreatedOperator { id }))
}

/// Manda un nuovo invito a chi non ha ancora scelto la password.
#[utoipa::path(post, path = "/platform/operators/{operator}/invitation", tag = "platform",
    params(("operator" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`console.invalid`: ha già la password")))]
pub async fn resend(
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let (name, email, invited) = crate::actions::data::platform_operators::invite_target(id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !invited {
        return Err(AppError::ConsoleInvalid("ha già la password".into()).into());
    }
    crate::sql::savepoint(async || -> Result<(), AppError> {
        send_invite(&state, &headers, id, &name, &email).await?;
        record(
            &operator,
            "operator.reinvite",
            Some(("operator", id)),
            json!({}),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}

/// Cambia nome ed email di un operatore.
#[utoipa::path(put, path = "/platform/operators/{operator}", tag = "platform", params(("operator" = Uuid, Path)),
    request_body = OperatorInput,
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.email_taken`")))]
pub async fn update(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(o): Valid<OperatorInput>,
) -> laravel::Result<NoContent> {
    let (name, email) = checked(&o, Some(id)).await?;
    change(&operator, id, &name, &email, "operator.update").await?;
    Ok(NoContent)
}

/// Nome ed email di un operatore, con la riga del registro (prima e dopo).
pub(crate) async fn change(
    operator: &Operator,
    id: Uuid,
    name: &str,
    email: &str,
    action: &str,
) -> Result<(), AppError> {
    let (old_name, old_email) = crate::actions::data::platform_operators::name_and_email(id)
        .await?
        .ok_or(AppError::NotFound)?;
    crate::actions::data::platform_operators::set_name_and_email(id, name, email)
        .await
        .map_err(|e| match crate::sql::constraint(&e) {
            Some("operator_email_key") => AppError::ConsoleEmailTaken,
            _ => e.into(),
        })?;
    record(
        operator,
        action,
        Some(("operator", id)),
        json!({ "before": { "name": old_name, "email": old_email },
                "after": { "name": name, "email": email } }),
    )
    .await?;
    Ok(())
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OperatorStatusInput {
    pub active: bool,
}

/// Disattiva (chiudendo le sue sessioni) o riattiva un operatore; non sé stesso.
#[utoipa::path(post, path = "/platform/operators/{operator}/status", tag = "platform",
    params(("operator" = Uuid, Path)), request_body = OperatorStatusInput,
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.self`")))]
pub async fn update_status(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(s): Valid<OperatorStatusInput>,
) -> laravel::Result<NoContent> {
    if id == operator.id {
        return Err(AppError::ConsoleSelf.into());
    }
    locked(&operator, async || {
        if !crate::actions::data::platform_operators::set_active(id, s.active).await? {
            return Err(AppError::NotFound);
        }
        let closed = if s.active {
            0
        } else {
            crate::actions::data::platform_operators::close_sessions(id).await?
        };
        let action = if s.active {
            "operator.activate"
        } else {
            "operator.deactivate"
        };
        record(
            &operator,
            action,
            Some(("operator", id)),
            json!({ "sessions_closed": closed }),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}

/// Toglie la verifica in due passaggi a un altro operatore (telefono e codici persi) e ne chiude le
/// sessioni: al prossimo accesso la riattiva.
#[utoipa::path(post, path = "/platform/operators/{operator}/reset-2fa", tag = "platform",
    params(("operator" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.self`")))]
pub async fn reset_two_factor(
    operator: Operator,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    if id == operator.id {
        return Err(AppError::ConsoleSelf.into());
    }
    crate::sql::savepoint(async || -> Result<(), AppError> {
        if !crate::actions::data::platform_operators::clear_two_factor(id).await? {
            return Err(AppError::NotFound);
        }
        crate::actions::data::platform_operators::close_sessions(id).await?;
        record(
            &operator,
            "operator.reset_2fa",
            Some(("operator", id)),
            json!({}),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}

/// Elimina un operatore (non sé stesso): non entra più, l'email si libera, nome e storico restano.
#[utoipa::path(delete, path = "/platform/operators/{operator}", tag = "platform", params(("operator" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.self`")))]
pub async fn destroy(operator: Operator, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    if id == operator.id {
        return Err(AppError::ConsoleSelf.into());
    }
    locked(&operator, async || {
        let email = crate::actions::data::platform_operators::soft_delete(id).await?;
        let email = email.ok_or(AppError::NotFound)?;
        crate::actions::data::platform_operators::close_sessions(id).await?;
        crate::actions::data::platform_operators::delete_invites(id).await?;
        record(
            &operator,
            "operator.delete",
            Some(("operator", id)),
            json!({ "email": email }),
        )
        .await?;
        Ok(())
    })
    .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OperatorInvitationAccept {
    /// Il token del link dell'invito.
    pub token: String,
    /// Almeno 12 caratteri.
    pub password: String,
}

/// Accetta l'invito scegliendo la password (link valido una volta, 48 ore): si apre la sessione
/// che attiva la verifica in due passaggi.
#[utoipa::path(post, path = "/platform/invitation/accept", tag = "platform",
    request_body = OperatorInvitationAccept,
    responses((status = 200, body = OperatorMe),
              (status = 400, body = ErrorBody, description = "`auth.token_invalid`, `auth.password_too_short`"),
              (status = 429, body = ErrorBody, description = "`rate_limited`")))]
pub async fn accept(
    state: Inject<AppState>,
    jar: CookieJar,
    client: Client,
    Valid(a): Valid<OperatorInvitationAccept>,
) -> laravel::Result<(CookieJar, Json<OperatorMe>)> {
    if a.password.len() > crate::actions::accounts::MAX_PASSWORD_BYTES {
        return Err(AppError::PasswordTooLong.into());
    }
    let count = a.password.chars().count();
    if !(MIN_PASSWORD..=200).contains(&count) {
        return Err(AppError::PasswordTooShort.into());
    }
    let hash = crate::auth::hash_password(&a.password).await?;
    let (id, name) = crate::sql::savepoint(async || -> Result<(Uuid, String), AppError> {
        let id =
            crate::actions::data::platform_operators::consume_invite(token_hash(a.token.trim()))
                .await?
                .ok_or(AppError::TokenInvalid)?;
        let name = crate::actions::data::platform_operators::set_first_password(id, &hash)
            .await?
            .ok_or(AppError::TokenInvalid)?;
        record_as(
            id,
            client.ip.as_deref(),
            "operator.accept",
            Some(("operator", id)),
            json!({}),
        )
        .await?;
        Ok((id, name))
    })
    .await?;
    let jar = open_session(&state, jar, &client, id, OperatorStage::Setup).await?;
    Ok((
        jar,
        Json(OperatorMe {
            name,
            stage: OperatorStage::Setup,
        }),
    ))
}
