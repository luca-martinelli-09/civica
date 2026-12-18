//! La tessera inclusa nell'iscrizione: quando un incasso paga per intero la voce del listino che è la
//! quota associativa di un tipo di tessera, chi è socio ha l'anno coperto e chi non lo è entra come
//! socio da ratificare (ammissione al pagamento). L'anno si calcola dal giorno dell'incasso.

use crate::sql::Fetch as _;
use chrono::{Datelike, NaiveDate};
use laravel::model::create;
use uuid::Uuid;

use crate::models;
use crate::support::time::from_naive;

use crate::models::Membership;

use crate::actions::memberships::{NewMembership, insert_membership};
use crate::error::AppError;
use crate::membership::{self, Duration};

/// Da chiamare dopo ogni incasso concluso, come per biglietti e prenotazioni.
pub(crate) async fn confirm_paid(payment: Uuid) -> Result<(), AppError> {
    type Due = (
        Uuid,
        Uuid,
        Uuid,
        Uuid,
        Option<String>,
        crate::sql::Jsonb<Vec<String>>,
        chrono::NaiveDate,
    );
    // le quote che questo incasso ha finito di pagare e che non hanno ancora dato il loro anno
    // SQL: catena di join fino al tipo di tessera, col filtro condiviso delle rate pagate e `not exists`
    let due: Vec<Due> = crate::sql::query_built(&format!(
        "select distinct c.id, c.person_id, t.legal_entity_id, t.id, op.membership_category, t.categories, y.received_on
         from payment y
         join payment_allocation pa on pa.tenant_id = y.tenant_id and pa.payment_id = y.id
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id
         join membership_type t on t.tenant_id = op.tenant_id and t.id = op.membership_type_id
         where y.id = $1 and y.status = 'succeeded' and c.cancelled_at is null and c.person_id is not null and {}
           and not exists (select 1 from membership_period mp where mp.charge_id = c.id)",
        crate::booking_shares::PAID
    ))
    .bind(payment).all()
    .await?;
    for (charge, person, entity, type_id, category, categories, paid_on) in due {
        let member = Membership::query()
            .filter(Membership::legal_entity_id.eq(entity) & Membership::person_id.eq(person))
            .filter(Membership::is_active())
            .value(Membership::id)
            .await?;
        let member = match member {
            Some(m) => m,
            None => {
                let category = category
                    .or_else(|| categories.0.first().cloned())
                    .ok_or(AppError::MembershipInvalid)?;
                insert_membership(&NewMembership {
                    legal_entity_id: entity,
                    admittee: crate::actions::memberships::Admittee::person(person),
                    membership_type_id: type_id,
                    category: &category,
                    admitted_on: paid_on,
                    admission_ref: None,
                    ratified_on: None,
                    application_id: None,
                })
                .await?
            }
        };
        // SQL: durata del tipo di tessera, con i giorni a 0
        let (kind, months, days, fixed_start, rollover): (String, i32, i32, Option<String>, Option<String>) =
            crate::sql::query(
                "select t.period_kind, t.duration_months, 0, t.fixed_start, t.rollover_day
                 from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
                 where m.id = $1",
            )
            .bind(member).one()
            .await?;
        let (starts_on, ends_on) = membership::period_for(
            kind == "rolling",
            Duration { months, days },
            fixed_start.as_deref(),
            rollover.as_deref(),
            paid_on,
        )
        .ok_or(AppError::MembershipInvalid)?;
        // l'anno già coperto (una quota registrata a mano) non si raddoppia
        // SQL: `insert … where not exists` in una sola istruzione (niente doppioni con due richieste)
        crate::sql::query(
            "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source, charge_id)
             select $1, m.membership_type_id, $2, $3, 'payment', $4 from membership m where m.id = $1
               and not exists (select 1 from membership_period where membership_id = $1 and starts_on <= $3 and ends_on >= $3)",
        )
        .bind(member)
        .bind(starts_on)
        .bind(ends_on)
        .bind(charge).exec()
        .await?;
        let today = crate::tenancy::today().await?;
        membership::recompute(Some(member), today, "quota pagata con l'iscrizione").await?;
    }
    Ok(())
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
    account: Uuid,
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
        created_by_account_id: account,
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
        recorded_by_account_id: account,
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
