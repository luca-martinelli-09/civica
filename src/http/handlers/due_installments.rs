//! Rate da pagare, scadute e in scadenza (lo scadenzario, analisi M6).

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::dunning::{OPEN, Open, policy_of};
use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DueQuery {
    /// Anche le rate che scadono entro questi giorni (predefinito 30).
    #[param(nullable)]
    pub within_days: Option<i64>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DueInstallment {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub description: String,
    pub due_date: NaiveDate,
    pub left_cents: i64,
    /// Giorni di ritardo (negativo = mancano ancora).
    pub days_late: i64,
    /// Oltre `escalate_after_days` della politica: da segnalare al responsabile.
    pub escalated: bool,
}

/// Rate da pagare: scadute e in scadenza, dalla più vecchia. Permesso `person.read`.
#[utoipa::path(get, path = "/installments/due", tag = "money", params(DueQuery), security(("session" = [])),
    responses((status = 200, body = Vec<DueInstallment>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<DueQuery>,
) -> laravel::Result<Json<Vec<DueInstallment>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: come le rate aperte dei solleciti, entro un intervallo di giorni
    let open: Vec<Open> = crate::sql::query_built(&format!(
        "{OPEN} and i.due_date <= (now() at time zone 'Europe/Rome')::date + make_interval(days => $1) order by i.due_date, person_name"
    ))
    .bind(
        // al più dieci anni: un numero enorme non deve riavvolgersi nel cast a `int`
        q.within_days.unwrap_or(30).clamp(0, 3660) as i32,
    ).all()
    .await?;
    let today = crate::tenancy::today().await?;
    Ok(Json(
        open.into_iter()
            .filter(|o| o.left_cents > 0)
            .map(|o| {
                let late = (today - o.due_date).num_days();
                let escalate = policy_of(&o)
                    .get("escalate_after_days")
                    .and_then(Value::as_i64);
                DueInstallment {
                    escalated: escalate.is_some_and(|d| late >= d),
                    id: o.id,
                    person_id: o.person_id,
                    person_name: o.person_name,
                    description: o.description,
                    due_date: o.due_date,
                    left_cents: o.left_cents,
                    days_late: late,
                }
            })
            .collect(),
    ))
}
