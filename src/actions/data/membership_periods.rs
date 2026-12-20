//! Le query di `http::handlers::membership_periods`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Il tipo di tessera di un socio non chiuso: id, tipo di periodo, mesi, giorni, inizio fisso e
/// giorno di rinnovo; `None` se il socio non c'è o è chiuso.
#[allow(clippy::type_complexity)]
pub async fn membership_type(
    membership: Uuid,
) -> laravel::Result<Option<(Uuid, String, i32, i32, Option<String>, Option<String>)>> {
    // SQL: durata del tipo di tessera da un `interval`
    crate::sql::query(
        "select t.id, t.period_kind, t.duration_months, 0, t.fixed_start, t.rollover_day
             from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
             where m.id = $1 and m.ended_on is null",
    )
    .bind(membership).optional()
    .await
}

/// Blocca il periodo del socio e dà l'incassato valido del suo addebito; `None` se il periodo non
/// è di quel socio.
pub async fn lock_period(membership: Uuid, period: Uuid) -> laravel::Result<Option<i64>> {
    // SQL: lucchetto sul periodo (`for update of mp`) con l'incassato valido del suo addebito
    crate::sql::query(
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
    .await
}

/// L'iscrizione è della persona socia e non è ritirata.
pub async fn enrollment_of_member(membership: Uuid, enrollment: Uuid) -> laravel::Result<bool> {
    // SQL: `exists` con il join fra socio e iscrizione sulla stessa persona
    crate::sql::query(
        "select exists (select 1 from enrollment e join membership m on m.tenant_id = e.tenant_id and m.person_id = e.person_id
                        where m.id = $1 and e.id = $2 and e.status <> 'withdrawn')",
    )
    .bind(membership)
    .bind(enrollment)
    .scalar_one()
    .await
}
