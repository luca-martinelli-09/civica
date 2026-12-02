//! La tessera inclusa nell'iscrizione: quando un incasso paga per intero la voce del listino che è la
//! quota associativa di un tipo di tessera, chi è socio ha l'anno coperto e chi non lo è entra come
//! socio da ratificare (ammissione al pagamento). L'anno si calcola dal giorno dell'incasso.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::AppError;
use crate::members::{NewMembership, insert_membership};
use crate::membership::{self, Duration};

/// Da chiamare dopo ogni incasso concluso, come per biglietti e prenotazioni.
pub(crate) async fn confirm_paid(conn: &mut PgConnection, payment: Uuid) -> Result<(), AppError> {
    type Due = (
        Uuid,
        Uuid,
        Uuid,
        Uuid,
        Option<String>,
        Vec<String>,
        chrono::NaiveDate,
    );
    // le quote che questo incasso ha finito di pagare e che non hanno ancora dato il loro anno
    let due: Vec<Due> = sqlx::query_as(&format!(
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
    .bind(payment)
    .fetch_all(&mut *conn)
    .await?;
    for (charge, person, entity, type_id, category, categories, paid_on) in due {
        let member: Option<Uuid> = sqlx::query_scalar(
            "select id from membership where legal_entity_id = $1 and person_id = $2 and ended_on is null",
        )
        .bind(entity)
        .bind(person)
        .fetch_optional(&mut *conn)
        .await?;
        let member = match member {
            Some(m) => m,
            None => {
                let category = category
                    .or_else(|| categories.first().cloned())
                    .ok_or(AppError::MembershipInvalid)?;
                insert_membership(
                    conn,
                    &NewMembership {
                        legal_entity_id: entity,
                        person_id: person,
                        membership_type_id: type_id,
                        category: &category,
                        admitted_on: paid_on,
                        admission_ref: None,
                        ratified_on: None,
                        application_id: None,
                    },
                )
                .await?
            }
        };
        let (kind, months, days, fixed_start, rollover): (String, i32, i32, Option<String>, Option<String>) =
            sqlx::query_as(
                "select t.period_kind, (extract(year from t.duration) * 12 + extract(month from t.duration))::int,
                        extract(day from t.duration)::int, t.fixed_start, t.rollover_day
                 from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
                 where m.id = $1",
            )
            .bind(member)
            .fetch_one(&mut *conn)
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
        sqlx::query(
            "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source, charge_id)
             select $1, m.membership_type_id, $2, $3, 'payment', $4 from membership m where m.id = $1
               and not exists (select 1 from membership_period where membership_id = $1 and starts_on <= $3 and ends_on >= $3)",
        )
        .bind(member)
        .bind(starts_on)
        .bind(ends_on)
        .bind(charge)
        .execute(&mut *conn)
        .await?;
        let today = crate::tenancy::today(&mut *conn).await?;
        membership::recompute(
            &mut *conn,
            Some(member),
            today,
            "quota pagata con l'iscrizione",
        )
        .await?;
    }
    Ok(())
}
