//! Il livello HTTP: gli handler delle risorse dell'API e il loro corpo JSON.

pub mod handlers;

use axum::body::Body;
use axum::extract::{FromRequest, FromRequestParts};
use axum::http::request::Parts;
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
        // Laravel legge un corpo che non è un oggetto (`"x"`, `[]`) come un input vuoto: con i campi
        // tutti facoltativi la richiesta passerebbe e azzererebbe i valori
        let (parts, body) = req.into_parts();
        let bytes = axum::body::Bytes::from_request(
            axum::http::Request::from_parts(parts.clone(), body),
            state,
        )
        .await
        .map_err(|e| laravel::abort_with(e.status(), "request.invalid"))?;
        if !bytes.is_empty()
            && !serde_json::from_slice::<serde_json::Value>(&bytes).is_ok_and(|v| v.is_object())
        {
            return Err(laravel::abort_with(
                StatusCode::BAD_REQUEST,
                "request.invalid",
            ));
        }
        let req = axum::http::Request::from_parts(parts, Body::from(bytes));
        let laravel::prelude::Valid(input) =
            laravel::prelude::Valid::<T>::from_request(req, state).await?;
        Ok(Self(input))
    }
}

/// Il corpo di una rotta che riceve un elenco: un array JSON, mai un oggetto (che `request.json()`
/// di Laravel leggerebbe come elenco vuoto, cioè "togli tutto").
pub fn json_list<T: laravel::validation::FromInput>(
    request: &laravel::http::Request,
) -> laravel::Result<Vec<T>> {
    require_json(request.header("content-type"))?;
    let raw: serde_json::Value = request.json()?;
    if !raw.is_array() {
        return Err(laravel::abort_with(
            StatusCode::BAD_REQUEST,
            "request.invalid",
        ));
    }
    request.json()
}

/// La query validata, come `Query` di Laravel, ma severa come era `Query` di axum: un valore che
/// non si legge (`?from=2026-1-5`, `?space_id=abc`) è un 400 `request.invalid`. Quello di Laravel
/// lo scarta in silenzio nei campi facoltativi, e un filtro scartato allarga la risposta (un
/// export di tutta la prima nota invece di un mese).
#[derive(Debug)]
pub struct Query<T>(pub T);

impl<S, T> FromRequestParts<S> for Query<T>
where
    S: Send + Sync,
    T: DeserializeOwned + laravel::http::QueryInput + Send,
{
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> laravel::Result<Self> {
        if axum::extract::Query::<T>::try_from_uri(&parts.uri).is_err() {
            return Err(laravel::abort_with(
                StatusCode::BAD_REQUEST,
                "request.invalid",
            ));
        }
        let laravel::http::Query(query) =
            laravel::http::Query::<T>::from_request_parts(parts, state).await?;
        Ok(Self(query))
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
