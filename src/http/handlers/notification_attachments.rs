//! Il PDF allegato a una comunicazione ricevuta, da riscaricare dall'area riservata.

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::notifications as data;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

/// Il documento allegato all'email (fattura, nota di credito, preventivo), rigenerato dall'origine:
/// dopo l'invio il PDF non resta nel messaggio. Solo per chi l'ha ricevuto; gli altri sono 404.
#[utoipa::path(get, path = "/notifications/{message}/attachment", tag = "portal",
    params(("message" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    let Some((kind, source)) = data::attachment_source(current.person_id, id).await? else {
        return Err(AppError::NotFound.into());
    };
    let (bytes, name) = match kind.as_str() {
        "estimate" => crate::actions::estimates::file(&state, &current.tenant, source).await?,
        _ => crate::actions::receipts::document_file(&state, source).await?,
    };
    let mut res = bytes.into_response();
    let headers = res.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{name}\""))
            .map_err(|e| AppError::Internal(e.to_string()))?,
    );
    Ok(res)
}
