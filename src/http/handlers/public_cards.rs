//! Verifica pubblica di una tessera dal QR: vale oggi o no. Nessun accesso.

use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;

use crate::error::{AppError, ErrorBody};

#[derive(Serialize, utoipa::ToSchema)]
pub struct CardCheck {
    pub entity_name: String,
    /// Nome e iniziale del cognome: basta a riconoscere chi la mostra.
    pub holder: String,
    pub member_number: i32,
    pub status_label: Option<String>,
    pub valid: bool,
    pub covered_until: Option<chrono::NaiveDate>,
}

/// Verifica pubblica di una tessera dal QR: vale oggi o no. Nessun accesso.
#[utoipa::path(get, path = "/public/cards/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = CardCheck), (status = 404, body = ErrorBody)))]
pub async fn show(
    tenant: crate::tenancy::Tenant,
    Params(code): Params<String>,
) -> laravel::Result<Json<CardCheck>> {
    let card =
        crate::actions::data::public_cards::find(&tenant.default_locale, &code.to_uppercase())
            .await?;
    let card = card.ok_or(AppError::NotFound)?;
    let holder = crate::actions::data::public_cards::holder(&code.to_uppercase()).await?;
    Ok(Json(CardCheck {
        entity_name: card.entity_name,
        holder,
        member_number: card.member_number,
        status_label: card.status_label,
        valid: card.valid,
        covered_until: card.covered_until,
    }))
}
