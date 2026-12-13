//! Le query di `http::handlers::enrollment_suspensions`.

use chrono::NaiveDate;
use laravel::db::{self, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Le rate non pagate dell'iscrizione che scadono da `starts_on` (fino a `ends_on` se l'effetto non
/// è `shift`), bloccate: id, addebito, scadenza e importo.
pub async fn unpaid(
    enrollment: Uuid,
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    effect: &str,
) -> laravel::Result<Vec<(Uuid, Uuid, NaiveDate, i64)>> {
    // SQL: rate senza incassi validi (`not exists` su ripartizioni e incassi), bloccate con `for update of`
    crate::sql::query(
        "select i.id, i.charge_id, i.due_date, i.amount_cents
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.due_date >= $2
           and ($3::date is null or $4 = 'shift' or i.due_date <= $3)
           and not exists (select 1 from payment_allocation pa join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                       where pa.installment_id = i.id and p.status not in ('failed', 'cancelled'))
         order by i.charge_id, i.due_date
         for update of i",
    )
    .bind(enrollment)
    .bind(starts_on)
    .bind(ends_on)
    .bind(effect)
    .all()
    .await
}

/// Una nuova rata dell'addebito.
pub async fn add_installment(
    charge: Uuid,
    seq: i16,
    due_date: laravel::time::civil::Date,
    amount_cents: i64,
) -> laravel::Result<()> {
    db::table("installment")
        .insert(values! {
            charge_id: charge,
            seq: seq,
            due_date: due_date,
            amount_cents: amount_cents,
        })
        .await?;
    Ok(())
}

/// Una rettifica `suspension` dell'addebito.
pub async fn add_adjustment(
    charge: Uuid,
    amount_cents: i64,
    reason: String,
    account: Uuid,
) -> laravel::Result<()> {
    db::table("charge_adjustment")
        .insert(values! {
            charge_id: charge,
            kind: "suspension",
            amount_cents: amount_cents,
            reason: reason,
            created_by_account_id: account,
        })
        .await?;
    Ok(())
}
