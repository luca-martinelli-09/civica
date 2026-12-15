//! Le righe per il RASD: tesserati, attività e collaboratori, e la loro comunicazione.

use crate::http::{Query, Valid};
use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::rasd::{
    ACTIVITY_KINDS, LEVELS, RasdActivity, RasdActivityData, RasdCard, RasdFilter, RasdKind,
    RasdWorker, activities, cards, notify, save_activity, workers,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PERSON_READ, PERSON_WRITE, STAFF_MANAGE};
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RasdQuery {
    #[param(nullable)]
    pub season_id: Option<Uuid>,
    /// Solo le righe già comunicate (`true`) o ancora da comunicare (`false`).
    #[param(nullable)]
    pub notified: Option<bool>,
}

/// I dati per il RASD.
#[derive(Serialize, utoipa::ToSchema)]
pub struct RasdRecords {
    pub cards: Vec<RasdCard>,
    pub activities: Vec<RasdActivity>,
    pub workers: Vec<RasdWorker>,
}

/// Tesserati, attività e collaboratori con i dati del portale. Permesso `person.read`.
#[utoipa::path(get, path = "/rasd", tag = "rasd", params(RasdQuery), security(("session" = [])),
    responses((status = 200, body = RasdRecords)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<RasdQuery>,
) -> laravel::Result<Json<RasdRecords>> {
    current.require(PERSON_READ).await?;
    let locale = &current.tenant.default_locale;
    let filter = RasdFilter {
        season_id: q.season_id,
        notified: q.notified,
    };
    Ok(Json(RasdRecords {
        cards: cards(filter).await?,
        activities: activities(locale, filter).await?,
        workers: workers(locale, filter).await?,
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RasdNoticeInput {
    pub kind: RasdKind,
    pub ids: Vec<Uuid>,
    /// Quando si è comunicato; assente toglie la comunicazione.
    #[schema(value_type = Option<NaiveDate>)]
    pub notified_on: Option<laravel::time::civil::Date>,
}

/// Segna come comunicate (o no) delle righe. Permesso `person.write` per i tesserati,
/// `offer.manage` per le attività, `staff.manage` per i collaboratori.
#[utoipa::path(post, path = "/rasd/notices", tag = "rasd", request_body = RasdNoticeInput, security(("session" = [])),
    responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(n): Valid<RasdNoticeInput>,
) -> laravel::Result<NoContent> {
    current
        .require(match n.kind {
            RasdKind::Cards => PERSON_WRITE,
            RasdKind::Activities => OFFER_MANAGE,
            RasdKind::Workers => STAFF_MANAGE,
        })
        .await?;
    notify(n.kind, &n.ids, n.notified_on.map(to_naive)).await?;
    Ok(NoContent)
}

/// I dati sportivi di un'attività. Permesso `offer.manage`.
#[utoipa::path(put, path = "/rasd/activities/{offer}", tag = "rasd", params(("offer" = Uuid, Path)), request_body = RasdActivityData,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`request.invalid`"),
        (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(d): Valid<RasdActivityData>,
) -> laravel::Result<NoContent> {
    current.require(OFFER_MANAGE).await?;
    let known = |list: &[(&str, &str)], code: &str| list.iter().any(|(c, _)| *c == code);
    if !known(ACTIVITY_KINDS, &d.kind) || !known(LEVELS, &d.level) {
        return Err(AppError::RequestInvalid("tipo e livello".into()).into());
    }
    if !save_activity(offer, Some(&d)).await? {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Toglie i dati sportivi: l'attività non si comunica. Permesso `offer.manage`.
#[utoipa::path(delete, path = "/rasd/activities/{offer}", tag = "rasd", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(OFFER_MANAGE).await?;
    if !save_activity(offer, None).await? {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
