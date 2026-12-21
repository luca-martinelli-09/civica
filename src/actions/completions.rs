//! Le iscrizioni concluse: quando l'offerta è finita (la sua data di fine, o quella della stagione)
//! chi la frequentava passa a `completed`, con la data di fine. Restano addebiti, rate, incassi e
//! modifiche: cambia solo che non si frequenta più (registro, avvisi, posti).

use laravel::db::{self, col};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::Enrollment;
use crate::sql::Fetch as _;

/// Conclude le iscrizioni delle offerte finite prima di oggi, nell'ente della transazione.
pub async fn complete_ended() -> Result<u64, AppError> {
    // SQL: `update … from` con la fine dell'offerta o della sua stagione, in una sola istruzione
    Ok(crate::sql::query(
        "update enrollment e set status = 'completed', ended_on = coalesce(e.ended_on, x.ends_on)
         from (select o.id, coalesce(o.ends_on, s.ends_on) as ends_on from offer o
               left join season s on s.tenant_id = o.tenant_id and s.id = o.season_id) x
         where e.offer_id = x.id and e.status = any($1)
           and coalesce(e.ended_on, x.ends_on) < (now() at time zone 'Europe/Rome')::date",
    )
    .bind(Enrollment::ATTENDING.to_vec())
    .exec()
    .await?)
}

/// `complete_ended` ente per ente (lavoro periodico). Restituisce quante iscrizioni.
pub async fn complete_all() -> Result<u64, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut done = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            done += complete_ended().await?;
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "iscrizioni concluse", one);
    }
    Ok(done)
}
