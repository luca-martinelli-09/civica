//! L'addebito della quota di un periodo coperto: collegarne uno che c'è già, crearlo, scollegarlo.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{Datelike, NaiveDate};
use laravel::http::{Created, Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_fees::{FeePay, FeePayer, FeeSaved, fee_charge, fee_method};
use crate::http::handlers::membership_periods::locked;
use crate::http::handlers::memberships::Period;
use crate::models::MembershipPolicy;
use crate::permissions::PAYMENT_RECORD;
use crate::support::time::to_naive;

#[derive(Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct ChargeCandidate {
    pub id: Uuid,
    pub description: String,
    /// Importo con le rettifiche.
    pub amount_cents: i64,
    /// Incassato, esclusi gli incassi falliti o annullati.
    pub paid_cents: i64,
    /// Scadenza della prima rata.
    pub due_on: Option<NaiveDate>,
    /// È una quota associativa (natura `membership_fee` o prezzo di un tipo di tessera).
    pub is_fee: bool,
    /// Porta l'anno del periodo (nella descrizione o come anno fiscale).
    pub same_year: bool,
}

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
    // SQL: rettifiche e incassato per addebito, l'anno del periodo confrontato con descrizione e anno fiscale
    let rows: Vec<ChargeCandidate> = crate::sql::query(
        "select c.id, c.description,
                c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a
                                                where a.tenant_id = c.tenant_id and a.charge_id = c.id), 0)::bigint as amount_cents,
                coalesce((select sum(pa.amount_cents) from installment i
                          join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where i.charge_id = c.id and p.status not in ('failed', 'cancelled')), 0)::bigint as paid_cents,
                (select min(i.due_date) from installment i where i.tenant_id = c.tenant_id and i.charge_id = c.id) as due_on,
                (coalesce(rc.revenue_nature_code, c.revenue_nature_code) = 'membership_fee'
                 or op.membership_type_id is not null) as is_fee,
                (c.fiscal_year = extract(year from mp.ends_on)
                 or c.description like '%' || extract(year from mp.ends_on)::int::text || '%') as same_year
         from membership_period mp
         join membership m on m.tenant_id = mp.tenant_id and m.id = mp.membership_id
         join charge c on c.tenant_id = m.tenant_id and c.party_id = m.party_id
         left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
         left join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id
         where mp.id = $1 and mp.membership_id = $2 and c.cancelled_at is null
           and not exists (select 1 from membership_period x where x.tenant_id = c.tenant_id and x.charge_id = c.id)
         order by is_fee desc, same_year desc, c.created_at desc, c.id",
    )
    .bind(period)
    .bind(id)
    .all()
    .await?;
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
    // SQL: lucchetto sull'addebito (`for update of c`): due periodi non prendono lo stesso
    let free: Option<Uuid> = crate::sql::query(
        "select c.id from charge c
         join membership m on m.tenant_id = c.tenant_id and m.party_id = c.party_id
         where c.id = $1 and m.id = $2 and c.cancelled_at is null
         for update of c",
    )
    .bind(l.charge_id)
    .bind(id)
    .scalar_optional()
    .await?;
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
    // SQL: tre colonne del tesseramento senza caricare il modello
    let (person, organization, entity): (Option<Uuid>, Option<Uuid>, Uuid) = crate::sql::query(
        "select person_id, organization_id, legal_entity_id from membership where id = $1",
    )
    .bind(id)
    .one()
    .await?;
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
