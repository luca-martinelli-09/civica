//! Fornitore finto di sviluppo: una pagina chiede l'email e il codice porta le affermazioni in
//! chiaro. Solo sviluppo e test (`SSO_DEV=true`).

use crate::http::Query;
use axum::response::{Html, Redirect};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::prelude::Inject;
// la pagina del fornitore finto invia un modulo HTML, come un fornitore vero
use laravel::prelude::Valid;

use crate::AppState;
use crate::actions::domains::url_escape;
use crate::error::AppError;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DevAuthorize {
    pub state: String,
    pub nonce: String,
    pub redirect_uri: String,
}

/// Pagina del fornitore finto: si sceglie l'email con cui "accedere". Solo con `SSO_DEV=true`.
#[utoipa::path(get, path = "/sso/dev/authorize", tag = "auth", params(DevAuthorize),
    responses((status = 200, description = "Modulo HTML"), (status = 404, description = "Fornitore finto spento")))]
pub async fn show(
    state: Inject<AppState>,
    Query(q): Query<DevAuthorize>,
) -> laravel::Result<Html<String>> {
    state.sso.provider("dev").ok_or(AppError::NotFound)?;
    let attr = |s: &str| {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
    };
    Ok(Html(format!(
        r#"<!doctype html><meta charset="utf-8"><title>Fornitore di sviluppo</title>
<form method="post" style="font-family:sans-serif;max-width:24rem;margin:4rem auto;display:grid;gap:.75rem">
<h1 style="font-size:1.2rem">Fornitore di accesso finto (solo sviluppo)</h1>
<label>Email <input name="email" type="email" required autofocus style="width:100%"></label>
<input type="hidden" name="state" value="{}"><input type="hidden" name="nonce" value="{}">
<input type="hidden" name="redirect_uri" value="{}">
<button>Accedi</button></form>"#,
        attr(&q.state),
        attr(&q.nonce),
        attr(&q.redirect_uri)
    )))
}

#[laravel::input]
#[validate(anyone)]
pub struct DevLogin {
    pub email: String,
    pub state: String,
    pub nonce: String,
    pub redirect_uri: String,
}

/// Il fornitore finto risponde con un codice che contiene le affermazioni in chiaro. Il modulo
/// della pagina arriva come form, che `Valid` legge come il JSON.
pub async fn authorize(
    state: Inject<AppState>,
    Valid(f): Valid<DevLogin>,
) -> laravel::Result<Redirect> {
    state.sso.provider("dev").ok_or(AppError::NotFound)?;
    if f.redirect_uri != state.sso.redirect_uri() {
        return Err(AppError::SsoFailed.into());
    }
    let email = f.email.trim().to_lowercase();
    let claims = serde_json::json!({
        "iss": "dev", "aud": "dev", "sub": format!("dev:{email}"), "email": email,
        "email_verified": true, "nonce": f.nonce, "exp": crate::support::time::now_utc().timestamp() + 300,
    });
    let code = URL_SAFE_NO_PAD.encode(claims.to_string());
    Ok(Redirect::to(&format!(
        "{}?state={}&code={code}",
        f.redirect_uri,
        url_escape(&f.state)
    )))
}
