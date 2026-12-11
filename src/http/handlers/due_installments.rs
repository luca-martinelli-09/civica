//! Rate da pagare, scadute e in scadenza (lo scadenzario, analisi M6).

use crate::http::Query;
use crate::sql::Fetch as _;
use axum::http::StatusCode;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::dunning::{OPEN, Open, policy_of};
use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;
use crate::pagination::PageQuery;
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DueQuery {
    /// Anche le rate che scadono entro questi giorni (predefinito 30).
    #[param(nullable)]
    pub within_days: Option<i64>,
    /// `late` solo le scadute, `upcoming` solo quelle che devono ancora scadere.
    #[param(nullable, inline)]
    pub state: Option<DueState>,
    /// Scadenza dal giorno.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Scadenza fino al giorno.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Residuo minimo in centesimi.
    #[param(nullable)]
    pub left_min: Option<i64>,
    /// Residuo massimo in centesimi.
    #[param(nullable)]
    pub left_max: Option<i64>,
    /// Solo le rate da segnalare al responsabile (`true`) o le altre (`false`).
    #[param(nullable)]
    pub escalated: Option<bool>,
    /// Testo cercato in nome e descrizione.
    #[param(nullable)]
    pub q: Option<String>,
    /// `due` (predefinito), `person`, `item`, `left`; `-` davanti per l'ordine inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    serde::Deserialize,
    laravel::prelude::Enum,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DueState {
    Late,
    Upcoming,
}

/// Una pagina dello scadenzario, col riepilogo delle scadute nell'intervallo.
#[derive(Serialize, utoipa::ToSchema)]
pub struct DuePage {
    pub items: Vec<DueInstallment>,
    /// Rate in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Rate scadute nell'intervallo (`within_days`), senza gli altri filtri.
    pub late_count: i64,
    /// Il loro residuo.
    pub late_cents: i64,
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

/// Rate da pagare: scadute e in scadenza, dalla più vecchia, a pagine. Permesso `person.read`.
#[utoipa::path(get, path = "/installments/due", tag = "money", params(DueQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = DuePage),
              (status = 400, body = crate::error::ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<DueQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<DuePage>> {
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
    let all: Vec<DueInstallment> = open
        .into_iter()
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
        .collect();
    let late = all.iter().filter(|d| d.days_late > 0);
    let (late_count, late_cents) = (
        late.clone().count() as i64,
        late.map(|d| d.left_cents).sum(),
    );
    // la segnalazione viene dalla politica di ogni ente: si filtra qui, non nella query
    let (from, to) = (q.from.map(to_naive), q.to.map(to_naive));
    let text =
        q.q.as_deref()
            .map(|t| t.trim().to_lowercase())
            .unwrap_or_default();
    let shown: Vec<DueInstallment> = all
        .into_iter()
        .filter(|d| match q.state {
            Some(DueState::Late) => d.days_late > 0,
            Some(DueState::Upcoming) => d.days_late <= 0,
            None => true,
        })
        .filter(|d| from.is_none_or(|f| d.due_date >= f) && to.is_none_or(|t| d.due_date <= t))
        .filter(|d| q.left_min.is_none_or(|m| d.left_cents >= m))
        .filter(|d| q.left_max.is_none_or(|m| d.left_cents <= m))
        .filter(|d| q.escalated.is_none_or(|e| d.escalated == e))
        .filter(|d| {
            text.is_empty()
                || format!("{} {}", d.person_name, d.description)
                    .to_lowercase()
                    .contains(&text)
        })
        .collect();
    let sort = q.sort.as_deref().filter(|s| !s.is_empty()).unwrap_or("due");
    let (name, desc) = sort
        .strip_prefix('-')
        .map_or((sort, false), |name| (name, true));
    let by: fn(&DueInstallment, &DueInstallment) -> std::cmp::Ordering = match name {
        "due" => |a, b| a.due_date.cmp(&b.due_date),
        "person" => |a, b| {
            a.person_name
                .to_lowercase()
                .cmp(&b.person_name.to_lowercase())
        },
        "item" => |a, b| {
            a.description
                .to_lowercase()
                .cmp(&b.description.to_lowercase())
        },
        "left" => |a, b| a.left_cents.cmp(&b.left_cents),
        _ => {
            return Err(laravel::abort_with(
                StatusCode::BAD_REQUEST,
                "request.invalid",
            ));
        }
    };
    let mut shown = shown;
    // stabile: a parità resta l'ordine della query (scadenza, nome)
    shown.sort_by(|a, b| if desc { by(b, a) } else { by(a, b) });
    let total = shown.len() as i64;
    let items = shown
        .into_iter()
        .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
        .take(usize::try_from(page.limit()).unwrap_or(0))
        .collect();
    Ok(Json(DuePage {
        items,
        total,
        page: page.page(),
        per_page: page.per_page(),
        late_count,
        late_cents,
    }))
}
