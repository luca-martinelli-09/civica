//! Una persona della famiglia dal portale: iscrizioni, rate e incassi.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::portal::{PortalPerson, visible};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalEnrollment {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub choices: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalDetail {
    pub person: PortalPerson,
    pub enrollments: Vec<PortalEnrollment>,
    pub charges: Vec<crate::actions::charges::Charge>,
    pub payments: Vec<crate::actions::payments::PersonPayment>,
}

/// Iscrizioni, rate e incassi di una persona della famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<PortalDetail>> {
    let locale = &current.tenant.default_locale;
    let person = visible(current.person_id, id).await?;
    // SQL: le scelte in un `array_agg` ordinato, date chrono del contratto
    let enrollments = crate::sql::query(
        "select e.id, e.offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name, e.status, e.created_at,
                coalesce((select array_agg(coalesce(c.label_i18n ->> $2, c.label_i18n ->> 'it') order by c.sort)
                          from enrollment_option x
                          join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                          where x.enrollment_id = e.id and x.removed_at is null), '{}') as choices
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.person_id = $1 order by e.created_at desc",
    )
    .bind(id)
    .bind(locale).all()
    .await?;
    let charges = crate::actions::charges::list(id, locale).await?;
    let payments = crate::actions::payments::list(id).await?;
    Ok(Json(PortalDetail {
        person,
        enrollments,
        charges,
        payments,
    }))
}
