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
use crate::actions::data::membership_fees as data;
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
    /// `cash`, `bank_transfer`, `pos`, `check`, `paypal`, `other`.
    pub method: String,
    /// Chi paga, se non è il socio (il genitore); per un ente socio, assente = l'ente.
    pub payer_person_id: Option<Uuid>,
    #[serde(default = "crate::support::yes")]
    pub issue_receipt: bool,
    pub note: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FeeSaved {
    /// Il periodo che la quota paga: quello aggiunto o, se il giorno era già coperto da un periodo
    /// senza quota, quello che c'era; assente per una quota gratuita su un giorno già coperto.
    pub period: Option<Period>,
    pub payment_id: Option<Uuid>,
    pub receipt: Option<crate::actions::receipts::Receipt>,
    /// Avvisi che non fermano la registrazione: `cash_account.missing` se nessun conto
    /// dell'entità accoglie il metodo, e l'incasso non compare in nessun conto della prima nota.
    pub warnings: Vec<String>,
}

/// La quota associativa pagata: il periodo coperto (se non c'è già), l'addebito «Quota associativa»
/// e l'incasso con la ricevuta, che finisce in prima nota. Con importo 0 solo il periodo. Se il
/// giorno è già coperto, la quota si collega a quel periodo; se quel periodo ha già la sua quota
/// (un addebito o il corso che la comprende), `membership.period_charged`. Vale anche
/// per una tessera cessata, per i pagamenti fino alla cessazione (lo storico).
/// Permessi `membership.admit` e, con un importo, `payment.record`.
#[utoipa::path(post, path = "/memberships/{membership}/fees", tag = "members", params(("membership" = Uuid, Path)),
    request_body = FeeInput, security(("session" = [])),
    responses((status = 201, body = FeeSaved),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`), `membership.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`membership.period_charged`")))]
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
    let (person, organization, entity, type_id, kind, months, days, fixed_start, rollover, ended) =
        data::fee_terms(id).await?.ok_or(AppError::NotFound)?;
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
    let source = if paying { "payment" } else { "manual" };
    let mut period = data::insert_period(id, type_id, starts_on, ends_on, source).await?;
    if period.is_none() && paying {
        // il giorno è già coperto (un rinnovo, un import): la quota è di quel periodo
        let (covered, charged) = data::covering_period(id, ends_on)
            .await?
            .ok_or(AppError::MembershipInvalid)?;
        if charged {
            return Err(AppError::MembershipPeriodCharged.into());
        }
        period = Some(covered);
    }
    let mut saved = FeeSaved {
        period,
        payment_id: None,
        receipt: None,
        warnings: vec![],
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
        saved.warnings = fee_warnings(entity, &f.method).await?;
    }
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "pagamento della quota").await?;
    Ok(Created(saved))
}

/// Gli avvisi di un incasso della quota: nessun conto dell'entità che accoglie il metodo.
pub(crate) async fn fee_warnings(entity: Uuid, method: &str) -> laravel::Result<Vec<String>> {
    // SQL: stesso confronto dei conti della prima nota (`ledger`), su `methods` in jsonb
    let found: bool = crate::sql::query(
        "select exists (select 1 from cash_account where legal_entity_id = $1 and methods @> jsonb_build_array($2::text))",
    )
    .bind(entity)
    .bind(method)
    .scalar_one()
    .await?;
    Ok(if found {
        vec![]
    } else {
        vec!["cash_account.missing".into()]
    })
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
    if let Some(person) = payer_person {
        crate::actions::checks::enforce(person, "payment").await?;
    }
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
