//! Periodi coperti dalla quota, registrati a mano.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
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
            "select t.id, t.period_kind, t.duration_months, 0, t.fixed_start, t.rollover_day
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PeriodChange {
    #[schema(value_type = chrono::NaiveDate)]
    pub starts_on: laravel::time::civil::Date,
    #[schema(value_type = chrono::NaiveDate)]
    pub ends_on: laravel::time::civil::Date,
}

/// Il periodo di un socio, chiuso col lucchetto: 404 se non è di quel socio.
pub(crate) async fn locked(
    membership: Uuid,
    period: Uuid,
) -> laravel::Result<(MembershipPeriod, i64)> {
    // SQL: lucchetto sul periodo (`for update of mp`) con l'incassato valido del suo addebito
    let paid: i64 = crate::sql::query(
        "select coalesce((select sum(pa.amount_cents) from installment i
                          join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where i.charge_id = mp.charge_id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from membership_period mp where mp.id = $1 and mp.membership_id = $2
         for update of mp",
    )
    .bind(period)
    .bind(membership)
    .scalar_optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let row = MembershipPeriod::query()
        .filter(MembershipPeriod::id.eq(period))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((row, paid))
}

/// Corregge le date di un periodo coperto; l'incasso della quota non cambia (si annulla e si
/// registra di nuovo). Il periodo non può sovrapporsi a un altro dello stesso socio. Ricalcola lo
/// stato. Permesso `membership.admit`.
#[utoipa::path(put, path = "/memberships/{membership}/periods/{period}", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)),
    request_body = PeriodChange, security(("session" = [])),
    responses((status = 200, body = Period), (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
    Valid(c): Valid<PeriodChange>,
) -> laravel::Result<laravel::http::Json<Period>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut row, _) = locked(id, period).await?;
    let (starts_on, ends_on) = (c.starts_on, c.ends_on);
    let overlap = MembershipPeriod::query()
        .filter(MembershipPeriod::membership_id.eq(id) & MembershipPeriod::id.ne(period))
        .filter(MembershipPeriod::starts_on.le(ends_on) & MembershipPeriod::ends_on.ge(starts_on))
        .exists()
        .await?;
    if ends_on < starts_on || overlap {
        return Err(AppError::MembershipInvalid.into());
    }
    update!(row { starts_on, ends_on }).await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "correzione di un periodo della quota").await?;
    Ok(laravel::http::Json(Period::from(row)))
}

/// Elimina un periodo coperto registrato per errore. Con un incasso valido è rifiutato
/// (`membership.fee_paid`): l'incasso si annulla prima, con la sua nota di credito; un addebito
/// ancora da pagare si annulla insieme al periodo. Ricalcola lo stato. Permesso `membership.admit`.
#[utoipa::path(delete, path = "/memberships/{membership}/periods/{period}", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Eliminato"), (status = 400, body = ErrorBody, description = "`membership.fee_paid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (row, paid) = locked(id, period).await?;
    if paid > 0 {
        return Err(AppError::MembershipFeePaid.into());
    }
    if let Some(charge) = row.charge_id {
        crate::actions::credit::cancel_charge(charge, "cancellation", "quota eliminata").await?;
    }
    MembershipPeriod::query()
        .filter(MembershipPeriod::id.eq(period))
        .delete()
        .await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "periodo della quota eliminato").await?;
    Ok(NoContent)
}
