//! Trasferimento di corso, gruppo o sezione (analisi M5): l'iscrizione si chiude come trasferita e
//! ne nasce una nuova collegata con la stessa logica dello sportello. Gli addebiti passano alla
//! nuova; la differenza di listino fra le due offerte diventa una rettifica `transfer` sulle sole
//! rate non ancora pagate (si annullano e si ricreano), o una rata nuova se non ce ne sono.

use crate::State;
use axum::Json;
use axum::extract::Path;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::enrollments::{EnrollInput, enroll};
use crate::error::{AppError, ErrorBody};
use crate::permissions::ENROLLMENT_WRITE;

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
async fn list_total(
    conn: &mut PgConnection,
    offer: Uuid,
    category: Option<&str>,
) -> Result<i64, AppError> {
    Ok(sqlx::query_scalar(
        "select coalesce(sum(amount_cents), 0)::bigint from offer_price
         where offer_id = $1 and mandatory and (participant_category is null or participant_category = $2)",
    )
    .bind(offer)
    .bind(category)
    .fetch_one(conn)
    .await?)
}

/// Applica la differenza alle rate non pagate dopo `from`, rifacendole; restituisce quanto applicato.
async fn apply_difference(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    enrollment: Uuid,
    from: NaiveDate,
    difference: i64,
) -> Result<i64, AppError> {
    if difference == 0 {
        return Ok(0);
    }
    let unpaid: Vec<(Uuid, Uuid, NaiveDate, i64)> = sqlx::query_as(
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
    .fetch_all(&mut *conn)
    .await?;
    let charge: Uuid = match unpaid.first() {
        Some(u) => u.1,
        None => sqlx::query_scalar(
            "select id from charge where enrollment_id = $1 and cancelled_at is null order by created_at limit 1",
        )
        .bind(enrollment)
        .fetch_optional(&mut *conn)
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
    sqlx::query(
        "insert into charge_adjustment (charge_id, kind, amount_cents, reason, created_by_account_id)
         values ($1, 'transfer', $2, 'Trasferimento', $3)",
    )
    .bind(charge)
    .bind(applied)
    .bind(current.id)
    .execute(&mut *conn)
    .await?;
    let total = left + applied;
    let dates: Vec<NaiveDate> = if rates.is_empty() {
        vec![from.max(crate::tenancy::today(conn).await?)]
    } else {
        rates.iter().map(|r| r.2).collect()
    };
    for r in &rates {
        sqlx::query("update installment set cancelled_at = now(), cancel_reason = 'Trasferimento' where id = $1")
            .bind(r.0)
            .execute(&mut *conn)
            .await?;
    }
    let next: i16 = sqlx::query_scalar(
        "select (coalesce(max(seq), 0) + 1)::smallint from installment where charge_id = $1",
    )
    .bind(charge)
    .fetch_one(&mut *conn)
    .await?;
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
        sqlx::query("insert into installment (charge_id, seq, due_date, amount_cents) values ($1, $2, $3, $4)")
            .bind(charge)
            .bind(next + i as i16)
            .bind(due)
            .bind(amount)
            .execute(&mut *conn)
            .await?;
    }
    Ok(applied)
}

/// La parte di una differenza a favore che le rate non pagate non coprono: riduce le rate già
/// pagate dopo `from`, dalla più lontana, e libera sugli incassi quanto pagato in più. Restituisce
/// (riduzione, importo liberato).
async fn reduce_paid(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    enrollment: Uuid,
    from: NaiveDate,
    mut excess: i64,
) -> Result<(i64, i64), AppError> {
    let paid: Vec<(Uuid, Uuid, NaiveDate, i64)> = sqlx::query_as(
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
    .fetch_all(&mut *conn)
    .await?;
    let (mut reduced, mut released) = (0, 0);
    for (id, charge, due, amount) in paid {
        if excess == 0 {
            break;
        }
        let cut = excess.min(amount);
        // le ripartizioni che contano, da spostare sulla rata ridotta fin dove ci stanno
        let allocations: Vec<(Uuid, i64)> = sqlx::query_as(
            "select pa.payment_id, pa.amount_cents from payment_allocation pa
             join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
             where pa.installment_id = $1 and p.status not in ('failed', 'cancelled') order by p.created_at",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        sqlx::query("delete from payment_allocation where installment_id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        sqlx::query("update installment set cancelled_at = now(), cancel_reason = 'Trasferimento' where id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        let mut room = amount - cut;
        if room > 0 {
            let kept: Uuid = sqlx::query_scalar(
                "insert into installment (charge_id, seq, due_date, amount_cents)
                 select $1, (coalesce(max(seq), 0) + 1)::smallint, $2, $3 from installment where charge_id = $1
                 returning id",
            )
            .bind(charge)
            .bind(due)
            .bind(room)
            .fetch_one(&mut *conn)
            .await?;
            for (payment, part) in &allocations {
                let moved = room.min(*part);
                if moved > 0 {
                    sqlx::query(
                        "insert into payment_allocation (payment_id, installment_id, amount_cents) values ($1, $2, $3)",
                    )
                    .bind(payment)
                    .bind(kept)
                    .bind(moved)
                    .execute(&mut *conn)
                    .await?;
                    room -= moved;
                }
                released += part - moved;
            }
        } else {
            released += allocations.iter().map(|a| a.1).sum::<i64>();
        }
        sqlx::query(
            "insert into charge_adjustment (charge_id, kind, amount_cents, reason, created_by_account_id)
             values ($1, 'transfer', $2, 'Trasferimento', $3)",
        )
        .bind(charge)
        .bind(-cut)
        .bind(current.id)
        .execute(&mut *conn)
        .await?;
        reduced += cut;
        excess -= cut;
    }
    Ok((reduced, released))
}

/// Trasferisce un'iscrizione a un'altra offerta. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{id}/transfer", tag = "offers", params(("id" = Uuid, Path)),
    request_body = TransferInput, security(("session" = [])),
    responses((status = 200, body = TransferOutcome), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`offer.full`: nessun posto nell'offerta di arrivo")))]
pub async fn transfer(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<TransferInput>,
) -> Result<Json<TransferOutcome>, AppError> {
    let effective_on = t.effective_on.unwrap_or_else(crate::tenancy::today_offline);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let (person, from_offer, category): (Uuid, Uuid, Option<String>) = sqlx::query_as(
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
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let outcome = enroll(
        &mut tx,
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
    sqlx::query(
        "update charge set enrollment_id = $2 where enrollment_id = $1 and cancelled_at is null",
    )
    .bind(id)
    .bind(outcome.id)
    .execute(&mut *tx)
    .await?;
    let difference = list_total(&mut tx, t.offer_id, category.as_deref()).await?
        - list_total(&mut tx, from_offer, category.as_deref()).await?;
    let applied = apply_difference(&mut tx, &current, outcome.id, effective_on, difference).await?;
    let (reduced, released) = reduce_paid(
        &mut tx,
        &current,
        outcome.id,
        effective_on,
        applied - difference,
    )
    .await?;
    crate::enrollments::promote(&mut tx, &current, from_offer).await?;
    tx.commit().await?;
    Ok(Json(TransferOutcome {
        id: outcome.id,
        status: outcome.status,
        difference_cents: applied - reduced,
        released_cents: released,
    }))
}
