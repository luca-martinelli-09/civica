//! La quota associativa pagata dalla scheda del socio: periodo, addebito, incasso e ricevuta.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{Datelike, NaiveDate};
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Period;
use crate::membership::{self, Duration};
use crate::models::{self, MembershipPolicy};
use crate::permissions::PAYMENT_RECORD;
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FeeInput {
    /// Giorno del pagamento: il periodo coperto si calcola dal tipo di tessera.
    #[schema(value_type = NaiveDate)]
    pub paid_on: laravel::time::civil::Date,
    /// Importo pagato; 0 = quota gratuita, solo il periodo.
    pub amount_cents: i64,
    /// `cash`, `bank_transfer`, `pos`, `check`, `other`.
    pub method: String,
    /// Chi paga, se non è il socio (il genitore); per un ente socio, assente = l'ente.
    pub payer_person_id: Option<Uuid>,
    #[serde(default = "crate::support::yes")]
    pub issue_receipt: bool,
    pub note: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FeeSaved {
    /// Il periodo aggiunto; assente se il giorno era già coperto.
    pub period: Option<Period>,
    pub payment_id: Option<Uuid>,
    pub receipt: Option<crate::actions::receipts::Receipt>,
}

/// La quota associativa pagata: il periodo coperto (se non c'è già), l'addebito «Quota associativa»
/// e l'incasso con la ricevuta, che finisce in prima nota. Con importo 0 solo il periodo. Vale anche
/// per una tessera cessata, per i pagamenti fino alla cessazione (lo storico).
/// Permessi `membership.admit` e, con un importo, `payment.record`.
#[utoipa::path(post, path = "/memberships/{membership}/fees", tag = "members", params(("membership" = Uuid, Path)),
    request_body = FeeInput, security(("session" = [])),
    responses((status = 201, body = FeeSaved),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`), `membership.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Params(id): Params<Uuid>,
    Valid(f): Valid<FeeInput>,
) -> laravel::Result<Created<FeeSaved>> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    let paying = f.amount_cents > 0;
    if f.amount_cents < 0 {
        return Err(invalid("importo").into());
    }
    if paying && !fee_method(&f.method) {
        return Err(invalid("metodo").into());
    }
    current.authorize(MembershipPolicy::admit, ()).await?;
    if paying {
        current.require(PAYMENT_RECORD).await?;
    }
    type Found = (
        Option<Uuid>,
        Option<Uuid>,
        Uuid,
        Uuid,
        String,
        i32,
        i32,
        Option<String>,
        Option<String>,
        Option<NaiveDate>,
    );
    // SQL: durata del tipo di tessera da un `interval`
    let (person, organization, entity, type_id, kind, months, days, fixed_start, rollover, ended): Found = crate::sql::query(
        "select m.person_id, m.organization_id, m.legal_entity_id, t.id, t.period_kind,
                t.duration_months, 0, t.fixed_start, t.rollover_day, m.ended_on
         from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.id = $1",
    )
    .bind(id).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    if ended.is_some_and(|e| to_naive(f.paid_on) > e) {
        return Err(invalid("la tessera è cessata prima di questo pagamento").into());
    }
    let (starts_on, ends_on) = membership::period_for(
        kind == "rolling",
        Duration { months, days },
        fixed_start.as_deref(),
        rollover.as_deref(),
        to_naive(f.paid_on),
    )
    .ok_or(AppError::MembershipInvalid)?;
    // SQL: `insert … where not exists` in una sola istruzione (niente doppioni con due richieste)
    let period: Option<Period> = crate::sql::query(
        "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
         select $1, $2, $3, $4, $5
         -- l'anno che la quota paga è già coperto (anche da un periodo più lungo): niente doppioni
         where not exists (select 1 from membership_period where membership_id = $1 and starts_on <= $4 and ends_on >= $4)
         returning id, starts_on, ends_on, source",
    )
    .bind(id)
    .bind(type_id)
    .bind(starts_on)
    .bind(ends_on)
    .bind(if paying { "payment" } else { "manual" }).optional()
    .await?;
    let mut saved = FeeSaved {
        period,
        payment_id: None,
        receipt: None,
    };
    if paying {
        let payer = FeePayer {
            entity,
            person,
            organization,
        };
        let pay = FeePay {
            method: &f.method,
            payer_person_id: f.payer_person_id,
            note: f.note.as_deref(),
        };
        let (charge, payment) = fee_charge(
            &current,
            &payer,
            ends_on.year(),
            f.amount_cents,
            to_naive(f.paid_on),
            Some(pay),
        )
        .await?;
        if let Some(p) = &saved.period {
            update!(models::MembershipPeriod::query().filter(models::MembershipPeriod::id.eq(p.id)) {
                charge_id: charge,
            })
            .await?;
        }
        if let Some(payment) = payment
            && f.issue_receipt
        {
            let origin = crate::tenancy::origin(&headers, state.secure_cookies);
            saved.receipt =
                Some(crate::actions::receipts::issue(&current.tenant, payment, &origin).await?);
        }
        saved.payment_id = payment;
    }
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "pagamento della quota").await?;
    Ok(Created(saved))
}

/// Un metodo con cui si registra a mano la quota: credito e voucher passano dalla loro funzione.
pub(crate) fn fee_method(method: &str) -> bool {
    crate::actions::payments::MANUAL_METHODS.contains(&method)
        && !["credit", "voucher"].contains(&method)
}

/// Chi deve la quota: il socio, persona o ente, nell'entità della tessera.
pub(crate) struct FeePayer {
    pub entity: Uuid,
    pub person: Option<Uuid>,
    pub organization: Option<Uuid>,
}

/// L'incasso della quota registrato subito.
pub(crate) struct FeePay<'a> {
    pub method: &'a str,
    /// Chi paga, se non è il socio (il genitore); per un ente socio, assente = l'ente.
    pub payer_person_id: Option<Uuid>,
    pub note: Option<&'a str>,
}

/// L'addebito «Quota associativa AAAA» con la rata unica che scade `on` e, con `pay`, l'incasso
/// che la paga quel giorno. Dà l'addebito e l'incasso; la ricevuta la chiede chi chiama.
pub(crate) async fn fee_charge(
    current: &CurrentAccount,
    payer: &FeePayer,
    year: i32,
    amount_cents: i64,
    on: NaiveDate,
    pay: Option<FeePay<'_>>,
) -> laravel::Result<(Uuid, Option<Uuid>)> {
    let charge = create!(models::Charge {
        legal_entity_id: payer.entity,
        person_id: payer.person,
        organization_id: payer.organization,
        source: "manual",
        // dopo il giorno di passaggio la quota copre anche l'anno dopo: è la quota di quello
        description: format!("Quota associativa {year}"),
        fiscal_year: on.year() as i16,
        list_amount_cents: amount_cents,
        revenue_nature_code: "membership_fee",
        created_by_account_id: current.id,
    })
    .await?
    .id;
    let installment = create!(models::Installment {
        charge_id: charge,
        seq: 1_i16,
        due_date: from_naive(on),
        amount_cents,
    })
    .await?
    .id;
    let Some(pay) = pay else {
        return Ok((charge, None));
    };
    // l'ente socio paga da sé, a meno che non paghi una persona per lui
    let payer_person = pay.payer_person_id.or(payer.person);
    let payer_organization = payer.organization.filter(|_| payer_person.is_none());
    let payment = create!(models::Payment {
        legal_entity_id: payer.entity,
        payer_person_id: payer_person,
        payer_organization_id: payer_organization,
        method: pay.method,
        amount_cents,
        status: "succeeded",
        received_on: from_naive(on),
        recorded_by_account_id: current.id,
        note: pay
            .note
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
    })
    .await
    .map_err(|_| AppError::PaymentInvalid("chi paga".into()))?
    .id;
    crate::actions::payments::allocate_to(payment, &[(installment, amount_cents)]).await?;
    Ok((charge, Some(payment)))
}
