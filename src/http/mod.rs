//! Il livello HTTP: gli handler delle risorse dell'API e il loro corpo JSON.

pub mod handlers;

use axum::body::Body;
use axum::extract::FromRequest;
use axum::http::{StatusCode, header};
use laravel::validation::ValidatesRequest;
use serde::de::DeserializeOwned;

/// Il corpo validato, come `Valid` di Laravel, ma solo con un `Content-Type` JSON (415 altrimenti,
/// come faceva `Json` di axum). `Valid` di Laravel accetta anche i moduli HTML, che una pagina di
/// un altro sottodominio può inviare col cookie della sessione senza chiedere nulla al browser;
/// il JSON invece vuole il permesso CORS, che l'API non dà.
#[derive(Debug)]
pub struct Valid<T>(pub T);

impl<S, T> FromRequest<S> for Valid<T>
where
    S: Send + Sync,
    T: DeserializeOwned + ValidatesRequest + Send,
{
    type Rejection = laravel::Error;

    async fn from_request(req: axum::http::Request<Body>, state: &S) -> laravel::Result<Self> {
        require_json(
            req.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
        )?;
        let laravel::prelude::Valid(input) =
            laravel::prelude::Valid::<T>::from_request(req, state).await?;
        Ok(Self(input))
    }
}

/// Rifiuta con 415 un corpo che non si dichiara JSON (per gli handler che leggono il corpo con
/// `request.json()`, che accetta anche i moduli): si passa il suo `Content-Type`.
pub fn require_json(content_type: Option<&str>) -> laravel::Result<()> {
    if is_json(content_type) {
        Ok(())
    } else {
        Err(laravel::abort_with(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "request.invalid",
        ))
    }
}

/// Lo stesso criterio di Laravel: `application/json` o un tipo `+json`.
fn is_json(content_type: Option<&str>) -> bool {
    let media = content_type
        .and_then(|v| v.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    media == "application/json" || media.ends_with("+json")
}

#[cfg(test)]
mod tests {
    use super::is_json;

    #[test]
    fn solo_il_json() {
        assert!(is_json(Some("application/json")));
        assert!(is_json(Some("Application/JSON; charset=utf-8")));
        assert!(is_json(Some("application/merge-patch+json")));
        assert!(!is_json(Some("application/x-www-form-urlencoded")));
        assert!(!is_json(Some("multipart/form-data; boundary=x")));
        assert!(!is_json(Some("text/plain")));
        assert!(!is_json(None));
    }
}
