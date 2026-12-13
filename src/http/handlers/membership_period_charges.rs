//! L'addebito della quota di un periodo coperto: collegarne uno che c'è già, crearlo, scollegarlo.

use crate::http::Valid;
use chrono::Datelike;
use laravel::http::{Created, Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::membership_period_charges::ChargeCandidate;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_fees::{FeePay, FeePayer, FeeSaved, fee_charge, fee_method};
use crate::http::handlers::membership_periods::locked;
use crate::http::handlers::memberships::Period;
use crate::models::MembershipPolicy;
use crate::permissions::PAYMENT_RECORD;
use crate::support::time::to_naive;

/// Gli addebiti del socio che si possono collegare al periodo: non annullati e non già di un altro
/// periodo; prima le quote associative dell'anno del periodo, poi i più recenti. Permesso `membership.admit`.
#[utoipa::path(get, path = "/memberships/{membership}/periods/{period}/charge-candidates", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = Vec<ChargeCandidate>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn candidates(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Json<Vec<ChargeCandidate>>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let rows = crate::actions::data::membership_period_charges::candidates(id, period).await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ChargeLink {
    pub charge_id: Uuid,
}

/// Collega al periodo un addebito del socio che c'è già. Il periodo compreso in un corso perde
/// l'iscrizione: la quota ora è quell'addebito. `membership.charge_unavailable` se l'addebito è di
/// un altro soggetto, annullato o già di un altro periodo. Permesso `membership.admit`.
#[utoipa::path(put, path = "/memberships/{membership}/periods/{period}/charge", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)),
    request_body = ChargeLink, security(("session" = [])),
    responses((status = 200, body = Period),
              (status = 400, body = ErrorBody, description = "`membership.charge_unavailable`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
    Valid(l): Valid<ChargeLink>,
) -> laravel::Result<Json<Period>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut row, _) = locked(id, period).await?;
    let free = crate::actions::data::membership_period_charges::lock_free(l.charge_id, id).await?;
    let taken = crate::models::MembershipPeriod::query()
        .filter(crate::models::MembershipPeriod::charge_id.eq(l.charge_id))
        .filter(crate::models::MembershipPeriod::id.ne(period))
        .exists()
        .await?;
    if free.is_none() || taken {
        return Err(AppError::MembershipChargeUnavailable.into());
    }
    update!(row {
        charge_id: Some(l.charge_id),
        enrollment_id: None::<Uuid>,
    })
    .await?;
    Ok(Json(Period::from(row)))
}

/// Scollega l'addebito dal periodo: l'addebito e i suoi incassi restano come sono, il periodo resta
/// coperto. Permesso `membership.admit`.
#[utoipa::path(delete, path = "/memberships/{membership}/periods/{period}/charge", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Scollegato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params((id, period)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut row, _) = locked(id, period).await?;
    update!(row {
        charge_id: None::<Uuid>
    })
    .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PeriodFeeInput {
    /// Importo della quota, maggiore di 0.
    pub amount_cents: i64,
    /// Giorno dell'incasso registrato subito; assente = la quota resta da pagare, con scadenza oggi.
    #[schema(value_type = Option<NaiveDate>)]
    pub paid_on: Option<laravel::time::civil::Date>,
    /// Con `paid_on`: `cash`, `bank_transfer`, `pos`, `check`, `other`.
    pub method: Option<String>,
    /// Chi paga, se non è il socio (il genitore); per un ente socio, assente = l'ente.
    pub payer_person_id: Option<Uuid>,
    #[serde(default = "crate::support::yes")]
    pub issue_receipt: bool,
    pub note: Option<String>,
}

/// Crea l'addebito «Quota associativa AAAA» (l'anno in cui il periodo finisce) per un periodo che
/// non ne ha uno e lo collega; con `paid_on` registra subito l'incasso, con la ricevuta. Il periodo
/// compreso in un corso perde l'iscrizione. Permessi `membership.admit` e `payment.record`.
#[utoipa::path(post, path = "/memberships/{membership}/periods/{period}/charge", tag = "members",
    params(("membership" = Uuid, Path), ("period" = Uuid, Path)),
    request_body = PeriodFeeInput, security(("session" = [])),
    responses((status = 201, body = FeeSaved),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`), `membership.invalid` (ha già un addebito)"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Params((id, period)): Params<(Uuid, Uuid)>,
    Valid(f): Valid<PeriodFeeInput>,
) -> laravel::Result<Created<FeeSaved>> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    if f.amount_cents <= 0 {
        return Err(invalid("importo").into());
    }
    let pay = match (f.paid_on, f.method.as_deref()) {
        (None, _) => None,
        (Some(on), Some(method)) if fee_method(method) => Some((to_naive(on), method)),
        (Some(_), _) => return Err(invalid("metodo").into()),
    };
    current.authorize(MembershipPolicy::admit, ()).await?;
    current.require(PAYMENT_RECORD).await?;
    let (mut row, _) = locked(id, period).await?;
    if row.charge_id.is_some() {
        return Err(AppError::MembershipInvalid.into());
    }
    let (person, organization, entity) =
        crate::actions::data::membership_period_charges::holder(id).await?;
    let on = match pay {
        Some((on, _)) => on,
        None => crate::tenancy::today().await?,
    };
    let payer = FeePayer {
        entity,
        person,
        organization,
    };
    let (charge, payment) = fee_charge(
        &current,
        &payer,
        to_naive(row.ends_on).year(),
        f.amount_cents,
        on,
        pay.map(|(_, method)| FeePay {
            method,
            payer_person_id: f.payer_person_id,
            note: f.note.as_deref(),
        }),
    )
    .await?;
    update!(row {
        charge_id: Some(charge),
        enrollment_id: None::<Uuid>,
    })
    .await?;
    let mut saved = FeeSaved {
        period: Some(Period::from(row)),
        payment_id: payment,
        receipt: None,
    };
    if let Some(payment) = payment
        && f.issue_receipt
    {
        let origin = crate::tenancy::origin(&headers, state.secure_cookies);
        saved.receipt =
            Some(crate::actions::receipts::issue(&current.tenant, payment, &origin).await?);
    }
    Ok(Created(saved))
}
