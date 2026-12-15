//! Il QR che l'insegnante mostra per far segnare le presenze dal portale.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use serde::Serialize;

use crate::AppState;
use crate::actions::lesson_checkins::{code, open};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Occurrence, OccurrencePolicy};
use crate::support::time::now_utc;

#[derive(Serialize, utoipa::ToSchema)]
pub struct LessonCheckinCode {
    /// L'indirizzo del portale da inquadrare.
    pub url: String,
    /// Il QR dell'indirizzo, in SVG.
    pub qr_svg: String,
    /// Quando prendere il prossimo.
    pub refresh_at: DateTime<Utc>,
    /// Le presenze segnate finora dal portale.
    pub checked_in: i64,
}

/// Il QR della lezione, valido pochi minuti: solo da mezz'ora prima dell'inizio alla fine.
/// L'insegnante della lezione o `occurrence.record`.
#[utoipa::path(get, path = "/occurrences/{occurrence}/checkin-code", tag = "register", params(("occurrence" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = LessonCheckinCode),
        (status = 400, body = ErrorBody, description = "`occurrence.invalid`: la lezione non è in corso"), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    o: Occurrence,
) -> laravel::Result<Json<LessonCheckinCode>> {
    current.authorize(OccurrencePolicy::record, &o).await?;
    if !open(&o) {
        return Err(AppError::OccurrenceInvalid("la lezione non è in corso".into()).into());
    }
    let (code, refresh_at) = code(current.tenant.id, o.id, now_utc());
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let url = format!("{origin}/portale/presenza?codice={code}");
    let qr_svg = qrcode::QrCode::new(&url)
        .map_err(|e| AppError::OccurrenceInvalid(format!("QR: {e}")))?
        .render::<qrcode::render::svg::Color>()
        .build();
    let checked_in = laravel::db::table("attendance")
        .filter(
            laravel::db::col("occurrence_id").eq(o.id)
                & laravel::db::col("checked_in_at").is_not_null(),
        )
        .count()
        .await? as i64;
    Ok(Json(LessonCheckinCode {
        url,
        qr_svg,
        refresh_at,
        checked_in,
    }))
}
