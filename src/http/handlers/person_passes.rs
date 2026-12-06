//! I titoli d'ingresso (carnet e abbonamenti) di una persona.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::{PAYMENT_RECORD, has};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Pass {
    pub id: Uuid,
    pub offer_name: String,
    /// Assente = abbonamento senza limite di ingressi.
    pub units_total: Option<i32>,
    pub used: i64,
    pub remaining: Option<i64>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    #[sqlx(json)]
    pub space_ids: Vec<Uuid>,
}

const PASSES: &str = "select t.id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name, t.units_total,
            coalesce((select sum(u.units) from pass_use u where u.pass_id = t.id), 0)::bigint as used,
            (t.units_total - coalesce((select sum(u.units) from pass_use u where u.pass_id = t.id), 0))::bigint as remaining,
            t.valid_from, t.valid_to, t.space_ids
     from pass t
     join enrollment e on e.tenant_id = t.tenant_id and e.id = t.enrollment_id
     join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id";

/// I titoli d'ingresso della persona: la segreteria di tutti, gli altri propri e dei figli.
#[utoipa::path(get, path = "/persons/{person}/passes", tag = "bookings", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Pass>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
) -> laravel::Result<Json<Vec<Pass>>> {
    if person != current.person_id && !has(current.id, PAYMENT_RECORD).await? {
        crate::actions::portal::visible(current.person_id, person).await?;
    }
    // SQL: il query builder non legge il jsonb di `space_ids` in un `Vec`
    let rows = crate::sql::query_built(&format!(
        "{PASSES} where t.person_id = $1 and e.status in ('active', 'trial') order by t.valid_to desc"
    ))
    .bind(person)
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}
