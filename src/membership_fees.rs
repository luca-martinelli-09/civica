//! La tessera inclusa nell'iscrizione: quando un incasso paga per intero la voce del listino che è la
//! quota associativa di un tipo di tessera, chi è socio ha l'anno coperto e chi non lo è entra come
//! socio da ratificare (ammissione al pagamento). L'anno si calcola dal giorno dell'incasso.

use crate::sql::Fetch as _;
use uuid::Uuid;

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
         where y.id = $1 and y.status = 'succeeded' and c.cancelled_at is null and {}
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
                    person_id: person,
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
        // SQL: durata del tipo di tessera da un `interval`
        let (kind, months, days, fixed_start, rollover): (String, i32, i32, Option<String>, Option<String>) =
            crate::sql::query(
                "select t.period_kind, (extract(year from t.duration) * 12 + extract(month from t.duration))::int,
                        extract(day from t.duration)::int, t.fixed_start, t.rollover_day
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
