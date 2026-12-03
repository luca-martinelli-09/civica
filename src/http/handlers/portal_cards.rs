//! Le tessere di una persona della famiglia, col QR per la verifica allo sportello, e in PDF.

use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use chrono::Datelike;
use laravel::db::{self, col, values};
use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalCard {
    pub entity_name: String,
    pub member_number: i32,
    pub type_name: Option<String>,
    pub status_label: Option<String>,
    /// Lo stato del socio rende valida la tessera.
    pub valid: bool,
    pub covered_until: Option<chrono::NaiveDate>,
    pub code: String,
    #[sqlx(skip)]
    pub verify_url: String,
    /// QR della verifica, in SVG.
    #[sqlx(skip)]
    pub qr_svg: String,
}

/// Validità della tessera: stato con l'effetto "tessera valida" e rapporto non cessato.
pub const CARD_SELECT: &str = "select e.name as entity_name, m.member_number,
        coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
        coalesce(r.label_i18n ->> $1, r.label_i18n ->> 'it') as status_label,
        (m.ended_on is null and coalesce(r.card_valid, false)) as valid,
        (select max(ends_on) from membership_period x where x.tenant_id = m.tenant_id and x.membership_id = m.id) as covered_until,
        m.card_code as code
     from membership m
     join legal_entity e on e.tenant_id = m.tenant_id and e.id = m.legal_entity_id
     left join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
     left join lateral (select * from membership_status_rule r
                        where r.tenant_id = m.tenant_id and r.legal_entity_id = m.legal_entity_id and r.code = m.status_code
                          and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)
                        order by r.membership_type_id is null limit 1) r on true";

/// Tessere di una persona della famiglia, con il QR per la verifica allo sportello. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PortalCard>), (status = 404, body = ErrorBody)))]
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Vec<PortalCard>>> {
    visible(current.person_id, id).await?;
    // il codice nasce alla prima richiesta della tessera
    db::table("membership")
        .filter(col("person_id").eq(id) & col("ended_on").is_null() & col("card_code").is_null())
        .update(values! {
            card_code: db::raw!("upper(substr(md5(gen_random_uuid()::text), 1, 16))"),
        })
        .await?;
    // SQL: la tessera con entità, stato e copertura da più tabelle (`CARD_SELECT`)
    let mut rows: Vec<PortalCard> = crate::sql::query_built(&format!(
        "{CARD_SELECT} where m.person_id = $2 and m.ended_on is null order by e.name"
    ))
    .bind(&current.tenant.default_locale)
    .bind(id)
    .all()
    .await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    for card in &mut rows {
        card.verify_url = format!("{origin}/tessera/{}", card.code);
        card.qr_svg = qrcode::QrCode::new(card.verify_url.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(180, 180)
            .build();
    }
    Ok(Json(rows))
}

/// La tessera in PDF dal modello "tessera" dell'ente (formato CR80, per la stampa su PVC), con il
/// QR della verifica. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards/{code}/pdf", tag = "portal",
    params(("person" = Uuid, Path), ("code" = String, Path)), security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn pdf(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params((id, code)): Params<(Uuid, String)>,
) -> laravel::Result<Response> {
    visible(current.person_id, id).await?;
    let (number, category, until, entity): (i32, String, Option<laravel::time::civil::Date>, Uuid) =
        db::table("membership as m")
            .select((
                "m.member_number",
                "m.category",
                db::raw!(
                    "(select max(ends_on) from membership_period x
                      where x.tenant_id = m.tenant_id and x.membership_id = m.id)"
                )
                .alias("until"),
                "m.legal_entity_id",
            ))
            .filter(
                col("m.person_id").eq(id)
                    & col("m.card_code").eq(&code)
                    & col("m.ended_on").is_null(),
            )
            .first()
            .await?
            .ok_or(AppError::NotFound)?;
    let until = until.map(crate::support::time::to_naive);
    crate::actions::document_templates::ensure_defaults().await?;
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
