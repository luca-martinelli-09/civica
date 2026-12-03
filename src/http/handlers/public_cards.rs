//! Verifica pubblica di una tessera dal QR: vale oggi o no. Nessun accesso.

use laravel::db::{self, col};
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;

use crate::error::{AppError, ErrorBody};
use crate::http::handlers::portal_cards::{CARD_SELECT, PortalCard};
use crate::sql::Fetch as _;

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
    // SQL: come sopra (`CARD_SELECT`)
    let card: Option<PortalCard> =
        crate::sql::query_built(&format!("{CARD_SELECT} where m.card_code = $2"))
            .bind(&tenant.default_locale)
            .bind(code.to_uppercase())
            .optional()
            .await?;
    let card = card.ok_or(AppError::NotFound)?;
    let holder: String = db::table("membership as m")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("m.tenant_id")) & col("p.id").eq(col("m.person_id")),
        )
        .select([db::raw!("p.first_name || ' ' || left(p.last_name, 1) || '.'").alias("holder")])
        .filter(col("m.card_code").eq(code.to_uppercase()))
        .sole()
        .await?;
    Ok(Json(CardCheck {
        entity_name: card.entity_name,
        holder,
        member_number: card.member_number,
        status_label: card.status_label,
        valid: card.valid,
        covered_until: card.covered_until,
    }))
}
