//! Accesso con Google e Microsoft (OpenID Connect, codice con PKCE): l'inizio sul dominio dell'ente
//! e il ritorno sull'indirizzo della piattaforma. Le regole sono in `actions::sso`.

use crate::http::Query;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use laravel::db::{self, values};
use laravel::prelude::{Inject, Params};

use crate::AppState;
use crate::actions::domains::{safe_next, url_escape};
use crate::actions::sso::{Pending, login_from_provider, pkce_challenge};
use crate::auth::{new_token, token_hash};
use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::tenancy::{Tenant, origin};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StartQuery {
    /// Pagina a cui tornare dopo l'accesso (solo percorsi di questo sito).
    pub next: Option<String>,
}

/// Comincia l'accesso: porta alla pagina del fornitore.
#[utoipa::path(get, path = "/auth/sso/{provider}/start", tag = "auth",
    params(("provider" = String, Path), StartQuery),
    responses((status = 303, description = "Alla pagina del fornitore"),
              (status = 404, body = crate::error::ErrorBody, description = "`not_found`: fornitore non attivo")))]
pub async fn start(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Params(provider): Params<String>,
    Query(q): Query<StartQuery>,
) -> laravel::Result<Redirect> {
    let p = state.sso.provider(&provider).ok_or(AppError::NotFound)?;
    let (state_token, nonce, verifier) = (new_token(), new_token(), new_token());
    db::table("platform.sso_state")
        .filter(db::raw!("expires_at < now()"))
        .delete()
        .await?;
    db::table("platform.sso_state")
        .insert(values! {
            state_hash: token_hash(&state_token),
            tenant_id: tenant.id,
            provider: p.id,
            nonce: &nonce,
            code_verifier: &verifier,
            return_origin: origin(&headers, state.secure_cookies),
            next_path: safe_next(q.next.as_deref()),
        })
        .await?;
    let url = format!(
        "{}?response_type=code&scope=openid%20email%20profile&client_id={}&redirect_uri={}&state={state_token}&nonce={nonce}&code_challenge={}&code_challenge_method=S256&prompt=select_account",
        p.authorize_url,
        url_escape(&p.client_id),
        url_escape(&state.sso.redirect_uri()),
        pkce_challenge(&verifier),
    );
    Ok(Redirect::to(&url))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CallbackQuery {
    pub state: Option<String>,
    pub code: Option<String>,
    /// Il fornitore segnala un errore (es. l'utente ha annullato).
    pub error: Option<String>,
}

/// Ritorno dal fornitore, sull'indirizzo della piattaforma: identifica l'account nell'ente e
/// passa al dominio di partenza già autenticati (o al secondo passaggio, se l'account ha la
/// verifica in due passaggi). Gli errori tornano alla pagina di accesso come `?sso=<codice>`.
#[utoipa::path(get, path = "/sso/callback", tag = "auth", params(CallbackQuery),
    responses((status = 303, description = "Al dominio dell'ente")))]
pub async fn callback(
    state: Inject<AppState>,
    Query(q): Query<CallbackQuery>,
) -> laravel::Result<Response> {
    let Some(state_token) = q.state else {
        return Err(AppError::SsoFailed.into());
    };
    // SQL: `delete … returning`: lo stato si consuma nella stessa istruzione che lo legge
    let pending: Pending = crate::sql::query(
        "delete from platform.sso_state where state_hash = $1 and expires_at > now()
         returning tenant_id, provider, nonce, code_verifier, return_origin, next_path",
    )
    .bind(token_hash(&state_token))
    .optional()
    .await?
    .ok_or(AppError::SsoFailed)?;
    let back = |code: &str| {
        Redirect::to(&format!(
            "{}/login?sso={}",
            pending.return_origin,
            url_escape(code)
        ))
        .into_response()
    };
    match login_from_provider(&state, &pending, q.code, q.error).await {
        Ok(url) => Ok(Redirect::to(&url).into_response()),
        Err(e @ (AppError::SsoFailed | AppError::SsoNoAccount)) => Ok(back(e.code())),
        Err(e) => Err(e.into()),
    }
}
