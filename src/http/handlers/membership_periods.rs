//! Periodi coperti dalla quota, registrati a mano.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Period;
use crate::membership::{self, Duration};
use crate::models::{MembershipPeriod, MembershipPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct QuotaInput {
    /// Giorno del pagamento della quota: il periodo coperto si calcola dal tipo di tessera.
    #[schema(value_type = NaiveDate)]
    pub paid_on: laravel::time::civil::Date,
}

/// Registra il pagamento della quota (finché gli incassi non arrivano con F4): crea il periodo
/// coperto e ricalcola lo stato. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships/{membership}/periods", tag = "members", params(("membership" = Uuid, Path)),
    request_body = QuotaInput, security(("session" = [])),
    responses((status = 201, body = Period), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(q): Valid<QuotaInput>,
) -> laravel::Result<Created<Period>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    // SQL: durata del tipo di tessera da un `interval`
    let (type_id, kind, months, days, fixed_start, rollover): (Uuid, String, i32, i32, Option<String>, Option<String>) =
        crate::sql::query(
            "select t.id, t.period_kind, (extract(year from t.duration) * 12 + extract(month from t.duration))::int,
                    extract(day from t.duration)::int, t.fixed_start, t.rollover_day
             from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
             where m.id = $1 and m.ended_on is null",
        )
        .bind(id).optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let (starts_on, ends_on) = membership::period_for(
        kind == "rolling",
        Duration { months, days },
        fixed_start.as_deref(),
        rollover.as_deref(),
        to_naive(q.paid_on),
    )
    .ok_or(AppError::MembershipInvalid)?;
    let period = create!(MembershipPeriod {
        membership_id: id,
        membership_type_id: type_id,
        starts_on: from_naive(starts_on),
        ends_on: from_naive(ends_on),
        source: "manual",
    })
    .await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "pagamento della quota").await?;
    Ok(Created(Period::from(period)))
}
