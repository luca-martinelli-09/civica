//! La tessera di una persona della famiglia in PDF, col QR per la verifica allo sportello.

use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use chrono::Datelike;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

/// La tessera in PDF dal modello "tessera" dell'ente (formato CR80, per la stampa su PVC), con il
/// QR della verifica. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards/{code}/pdf", tag = "portal",
    params(("person" = Uuid, Path), ("code" = String, Path)), security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params((id, code)): Params<(Uuid, String)>,
) -> laravel::Result<Response> {
    visible(current.person_id, id).await?;
    let (number, category, until, entity) = crate::actions::data::portal_cards::card(id, &code)
        .await?
        .ok_or(AppError::NotFound)?;
    let until = until.map(crate::support::time::to_naive);
    let mut data = crate::actions::document_templates::context_for(
        &current.tenant,
        "membership_card",
        Some(id),
        Some(entity),
        &code,
    )
    .await?;
    data["membership"] = serde_json::json!({
        "number": number,
        "year": until.map_or_else(|| crate::tenancy::today_offline().year(), |u| u.year()),
        "category": category,
        "valid_until": until.map(|u| u.to_string()),
    });
    let verify_url = format!(
        "{}/tessera/{code}",
        crate::tenancy::origin(&headers, state.secure_cookies)
    );
    data["document"]["verify_url"] = serde_json::json!(verify_url);
    data["document"]["qr_svg"] = serde_json::json!(
        qrcode::QrCode::new(verify_url.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(90, 90)
            .build()
    );
    let (page, paper) = crate::layouts::render_latest("tessera", &data).await?;
    let bytes = crate::pdf::render(state.pdf_service.as_deref(), page, paper, false).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"tessera-{number}.pdf\""),
            ),
        ],
        bytes,
    )
        .into_response())
}
