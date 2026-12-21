//! Le query di `http::handlers::enrollment_transfers`.

use chrono::NaiveDate;
use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;
use crate::support::time::from_naive;

/// Una rata: id, addebito, scadenza, importo.
pub type Rate = (Uuid, Uuid, NaiveDate, i64);

/// Una rettifica `transfer` su un addebito.
pub async fn adjust(account_id: Uuid, charge: Uuid, amount: i64) -> laravel::Result<u64> {
    db::table("charge_adjustment")
        .insert(values! {
            charge_id: charge,
            kind: "transfer",
            amount_cents: amount,
            reason: "Trasferimento",
            created_by_account_id: account_id,
        })
        .await
}

/// Una rata nuova di un addebito.
pub async fn add_installment(
    charge: Uuid,
    seq: i16,
    due: NaiveDate,
    amount: i64,
) -> laravel::Result<u64> {
    db::table("installment")
        .insert(values! {
            charge_id: charge,
            seq: seq,
            due_date: from_naive(due),
            amount_cents: amount,
        })
        .await
}

/// Le rate non pagate dell'iscrizione dopo `from`, bloccate.
pub async fn unpaid(enrollment: Uuid, from: NaiveDate) -> laravel::Result<Vec<Rate>> {
    // SQL: rate senza incassi validi (`not exists` su ripartizioni e incassi), bloccate con `for update of`
    crate::sql::query(
        "select i.id, i.charge_id, i.due_date, i.amount_cents
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.due_date > $2
           and not exists (select 1 from payment_allocation pa join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                       where pa.installment_id = i.id and p.status not in ('failed', 'cancelled'))
         order by i.due_date, i.seq
         for update of i",
    )
    .bind(enrollment)
    .bind(from)
    .all()
    .await
}

/// Il primo addebito non annullato dell'iscrizione.
pub async fn first_charge(enrollment: Uuid) -> laravel::Result<Option<Uuid>> {
    db::table("charge")
        .filter(col("enrollment_id").eq(enrollment) & col("cancelled_at").is_null())
        .order_by("created_at")
        .value("id")
        .await
}

/// Le rate pagate dell'iscrizione dopo `from`, dalla più lontana, bloccate.
pub async fn paid(enrollment: Uuid, from: NaiveDate) -> laravel::Result<Vec<Rate>> {
    // SQL: rate con incassi validi (`exists` su ripartizioni e incassi), bloccate con `for update of`
    crate::sql::query(
        "select i.id, i.charge_id, i.due_date, i.amount_cents
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.due_date > $2
           and exists (select 1 from payment_allocation pa join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                       where pa.installment_id = i.id and p.status not in ('failed', 'cancelled'))
         order by i.due_date desc, i.seq desc
         for update of i",
    )
    .bind(enrollment)
    .bind(from)
    .all()
    .await
}

/// Le ripartizioni valide di una rata (incasso, importo), dalla più vecchia.
pub async fn allocations(installment: Uuid) -> laravel::Result<Vec<(Uuid, i64)>> {
    db::table("payment_allocation as pa")
        .join(
            "payment as p",
            col("p.tenant_id").eq(col("pa.tenant_id")) & col("p.id").eq(col("pa.payment_id")),
        )
        .select(["pa.payment_id", "pa.amount_cents"])
        .filter(col("pa.installment_id").eq(installment))
        .filter(col("p.status").is_not_in(["failed", "cancelled"]))
        .order_by("p.created_at")
        .get()
        .await
}

/// Toglie tutte le ripartizioni di una rata.
pub async fn delete_allocations(installment: Uuid) -> laravel::Result<u64> {
    db::table("payment_allocation")
        .filter(col("installment_id").eq(installment))
        .delete()
        .await
}

/// Una rata nuova col numero successivo dell'addebito: il suo id.
pub async fn insert_next_installment(
    charge: Uuid,
    due: NaiveDate,
    amount: i64,
) -> laravel::Result<Uuid> {
    // SQL: `insert … select` col numero successivo e `returning` dell'id, in una sola istruzione
    crate::sql::query(
        "insert into installment (charge_id, seq, due_date, amount_cents)
                 select $1, (coalesce(max(seq), 0) + 1)::smallint, $2, $3 from installment where charge_id = $1
                 returning id",
    )
    .bind(charge)
    .bind(due)
    .bind(amount)
    .scalar_one()
    .await
}

/// Ripartisce parte di un incasso su una rata.
pub async fn allocate(payment: Uuid, installment: Uuid, amount: i64) -> laravel::Result<u64> {
    db::table("payment_allocation")
        .insert(values! {
            payment_id: payment,
            installment_id: installment,
            amount_cents: amount,
        })
        .await
}

/// Chiude l'iscrizione come trasferita all'offerta `offer`: persona, offerta di partenza e
/// categoria del partecipante, se l'iscrizione si poteva trasferire.
pub async fn close_transferred(
    id: Uuid,
    offer: Uuid,
    effective_on: NaiveDate,
) -> laravel::Result<Option<(Uuid, Uuid, Option<String>)>> {
    // SQL: `update … from … returning` col nome dell'offerta d'arrivo, in una sola istruzione
    crate::sql::query(
        "update enrollment e set status = 'transferred', ended_on = $3,
                withdrawal_reason = 'Trasferimento a ' || coalesce(o.name_i18n ->> 'it', '')
         from offer o
         where e.id = $1 and o.id = $2 and e.offer_id <> $2
           and e.status not in ('withdrawn', 'rejected', 'transferred', 'completed', 'waitlisted')
         returning e.person_id, e.offer_id, e.participant_category",
    )
    .bind(id)
    .bind(offer)
    .bind(effective_on)
    .optional()
    .await
}

/// Passa gli addebiti non annullati di un'iscrizione a un'altra.
pub async fn move_charges(from: Uuid, to: Uuid) -> laravel::Result<u64> {
    db::table("charge")
        .filter(col("enrollment_id").eq(from) & col("cancelled_at").is_null())
        .update(values! { enrollment_id: to })
        .await
}
