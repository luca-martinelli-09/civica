//! Trasferimento di corso, gruppo o sezione (analisi M5): l'iscrizione si chiude come trasferita e
//! ne nasce una nuova collegata con la stessa logica dello sportello. Gli addebiti passano alla
//! nuova; la differenza di listino fra le due offerte diventa una rettifica `transfer` sulle sole
//! rate non ancora pagate (si annullano e si ricreano), o una rata nuova se non ce ne sono.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use chrono::NaiveDate;
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actions::enrollments::{EnrollInput, enroll};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::EnrollmentPolicy;
use crate::support::time::from_naive;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TransferInput {
    pub offer_id: Uuid,
    /// Data del passaggio (predefinita oggi): conta per le rate da ricalcolare.
    #[serde(default)]
    pub effective_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TransferOutcome {
    /// La nuova iscrizione.
    pub id: Uuid,
    pub status: String,
    /// Differenza applicata alle rate (negativa = si paga meno).
    pub difference_cents: i64,
    /// Già pagato che torna libero sugli incassi, da rimborsare o mettere a credito.
    pub released_cents: i64,
}

/// Listino obbligatorio di un'offerta per una categoria di partecipante.
pub(crate) async fn list_total(offer: Uuid, category: Option<&str>) -> laravel::Result<i64> {
    Ok(db::table("offer_price")
        .filter(col("offer_id").eq(offer) & col("mandatory").eq(true))
        .filter(col("participant_category").is_null() | col("participant_category").eq(category))
        .sum("amount_cents")
        .await?
        .unwrap_or(0))
}

/// Annulla una rata col suo motivo.
pub(crate) async fn cancel_installment(id: Uuid, reason: &str) -> laravel::Result<u64> {
    db::table("installment")
        .filter(col("id").eq(id))
        .update(values! { cancelled_at: laravel::now().timestamp(), cancel_reason: reason })
        .await
}

/// Il numero della prossima rata di un addebito.
pub(crate) async fn next_seq(charge: Uuid) -> laravel::Result<i16> {
    let last: Option<i16> = db::table("installment")
        .filter(col("charge_id").eq(charge))
        .max("seq")
        .await?;
    Ok(last.unwrap_or(0) + 1)
}

/// Una rettifica `transfer` su un addebito.
async fn adjust(current: &CurrentAccount, charge: Uuid, amount: i64) -> laravel::Result<u64> {
    db::table("charge_adjustment")
        .insert(values! {
            charge_id: charge,
            kind: "transfer",
            amount_cents: amount,
            reason: "Trasferimento",
            created_by_account_id: current.id,
        })
        .await
}

/// Una rata nuova di un addebito.
async fn add_installment(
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

/// Applica la differenza alle rate non pagate dopo `from`, rifacendole; restituisce quanto applicato.
async fn apply_difference(
    current: &CurrentAccount,
    enrollment: Uuid,
    from: NaiveDate,
    difference: i64,
) -> Result<i64, AppError> {
    if difference == 0 {
        return Ok(0);
    }
    // SQL: rate senza incassi validi (`not exists` su ripartizioni e incassi), bloccate con `for update of`
    let unpaid: Vec<(Uuid, Uuid, NaiveDate, i64)> = crate::sql::query(
        "select i.id, i.charge_id, i.due_date, i.amount_cents
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.due_date > $2
           and not exists (select 1 from payment_allocation pa join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                       where pa.installment_id = i.id and p.status not in ('failed', 'cancelled'))
         order by i.due_date, i.seq
         for update of i",
    )
    .bind(enrollment)
    .bind(from).all()
    .await?;
    let charge: Uuid = match unpaid.first() {
        Some(u) => u.1,
        None => db::table("charge")
            .filter(col("enrollment_id").eq(enrollment) & col("cancelled_at").is_null())
            .order_by("created_at")
            .value("id")
            .await?
            .ok_or_else(|| AppError::PaymentInvalid("nessun addebito da correggere".into()))?,
    };
    let rates: Vec<&(Uuid, Uuid, NaiveDate, i64)> =
        unpaid.iter().filter(|u| u.1 == charge).collect();
    let left: i64 = rates.iter().map(|r| r.3).sum();
    // una differenza a favore oltre le rate non pagate va su quelle pagate (`reduce_paid`)
    let applied = difference.max(-left);
    if applied == 0 {
        return Ok(0);
    }
    adjust(current, charge, applied).await?;
    let total = left + applied;
    let dates: Vec<NaiveDate> = if rates.is_empty() {
        vec![from.max(crate::tenancy::today().await?)]
    } else {
        rates.iter().map(|r| r.2).collect()
    };
    for r in &rates {
        cancel_installment(r.0, "Trasferimento").await?;
    }
    let next = next_seq(charge).await?;
    let each = total / dates.len() as i64;
    for (i, due) in dates.iter().enumerate() {
        let amount = if i + 1 == dates.len() {
            total - each * (dates.len() as i64 - 1)
        } else {
            each
        };
        if amount <= 0 {
            continue;
        }
        add_installment(charge, next + i as i16, *due, amount).await?;
    }
    Ok(applied)
}

/// La parte di una differenza a favore che le rate non pagate non coprono: riduce le rate già
/// pagate dopo `from`, dalla più lontana, e libera sugli incassi quanto pagato in più. Restituisce
/// (riduzione, importo liberato).
async fn reduce_paid(
    current: &CurrentAccount,
    enrollment: Uuid,
    from: NaiveDate,
    mut excess: i64,
) -> Result<(i64, i64), AppError> {
    // SQL: rate con incassi validi (`exists` su ripartizioni e incassi), bloccate con `for update of`
    let paid: Vec<(Uuid, Uuid, NaiveDate, i64)> = crate::sql::query(
        "select i.id, i.charge_id, i.due_date, i.amount_cents
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.due_date > $2
           and exists (select 1 from payment_allocation pa join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                       where pa.installment_id = i.id and p.status not in ('failed', 'cancelled'))
         order by i.due_date desc, i.seq desc
         for update of i",
    )
    .bind(enrollment)
    .bind(from).all()
    .await?;
    let (mut reduced, mut released) = (0, 0);
    for (id, charge, due, amount) in paid {
        if excess == 0 {
            break;
        }
        let cut = excess.min(amount);
        // le ripartizioni che contano, da spostare sulla rata ridotta fin dove ci stanno
        let allocations: Vec<(Uuid, i64)> = db::table("payment_allocation as pa")
            .join(
                "payment as p",
                col("p.tenant_id").eq(col("pa.tenant_id")) & col("p.id").eq(col("pa.payment_id")),
            )
            .select(["pa.payment_id", "pa.amount_cents"])
            .filter(col("pa.installment_id").eq(id))
            .filter(col("p.status").is_not_in(["failed", "cancelled"]))
            .order_by("p.created_at")
            .get()
            .await?;
        db::table("payment_allocation")
            .filter(col("installment_id").eq(id))
            .delete()
            .await?;
        cancel_installment(id, "Trasferimento").await?;
        let mut room = amount - cut;
        if room > 0 {
            // SQL: `insert … select` col numero successivo e `returning` dell'id, in una sola istruzione
            let kept: Uuid = crate::sql::query(
                "insert into installment (charge_id, seq, due_date, amount_cents)
                 select $1, (coalesce(max(seq), 0) + 1)::smallint, $2, $3 from installment where charge_id = $1
                 returning id",
            )
            .bind(charge)
            .bind(due)
            .bind(room).scalar_one()
            .await?;
            for (payment, part) in &allocations {
                let moved = room.min(*part);
                if moved > 0 {
                    db::table("payment_allocation")
                        .insert(values! {
                            payment_id: *payment,
                            installment_id: kept,
                            amount_cents: moved,
                        })
                        .await?;
                    room -= moved;
                }
                released += part - moved;
            }
        } else {
            released += allocations.iter().map(|a| a.1).sum::<i64>();
        }
        adjust(current, charge, -cut).await?;
        reduced += cut;
        excess -= cut;
    }
    Ok((reduced, released))
}

/// Trasferisce un'iscrizione a un'altra offerta. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/transfer", tag = "offers", params(("enrollment" = Uuid, Path)),
    request_body = TransferInput, security(("session" = [])),
    responses((status = 200, body = TransferOutcome), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`offer.full`: nessun posto nell'offerta di arrivo")))]
pub async fn transfer(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<TransferInput>,
) -> Result<Json<TransferOutcome>, AppError> {
    let effective_on = t.effective_on.unwrap_or_else(crate::tenancy::today_offline);
    current.authorize(EnrollmentPolicy::write, ()).await?;
    // SQL: `update … from … returning` col nome dell'offerta d'arrivo, in una sola istruzione
    let (person, from_offer, category): (Uuid, Uuid, Option<String>) = crate::sql::query(
        "update enrollment e set status = 'transferred', ended_on = $3,
                withdrawal_reason = 'Trasferimento a ' || coalesce(o.name_i18n ->> 'it', '')
         from offer o
         where e.id = $1 and o.id = $2 and e.offer_id <> $2
           and e.status not in ('withdrawn', 'rejected', 'transferred', 'waitlisted')
         returning e.person_id, e.offer_id, e.participant_category",
    )
    .bind(id)
    .bind(t.offer_id)
    .bind(effective_on)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let outcome = enroll(
        &current,
        t.offer_id,
        &EnrollInput {
            person_id: person,
            choices: vec![],
            participant_category: category.clone(),
            channel: "desk".into(),
            signatures: vec![],
            parent_enrollment_id: None,
            transferred_from: Some(id),
            promo_code: None,
        },
    )
    .await?;
    if outcome.status == "waitlisted" {
        return Err(AppError::OfferFull);
    }
    db::table("charge")
        .filter(col("enrollment_id").eq(id) & col("cancelled_at").is_null())
        .update(values! { enrollment_id: outcome.id })
        .await?;
    let difference = list_total(t.offer_id, category.as_deref()).await?
        - list_total(from_offer, category.as_deref()).await?;
    let applied = apply_difference(&current, outcome.id, effective_on, difference).await?;
    let (reduced, released) =
        reduce_paid(&current, outcome.id, effective_on, applied - difference).await?;
    crate::actions::enrollments::promote(&current, from_offer).await?;
    Ok(Json(TransferOutcome {
        id: outcome.id,
        status: outcome.status,
        difference_cents: applied - reduced,
        released_cents: released,
    }))
}
