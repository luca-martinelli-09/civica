//! Sospensione dell'iscrizione (analisi M5): infortunio, malattia, gravidanza, assenza lunga. Lo
//! stato diventa `suspended` (il posto resta occupato) e le rate non pagate seguono la politica
//! dell'offerta o del tipo di offerta: spostate in avanti della durata, ridotte (annullate quelle del
//! periodo, con una rettifica) o dovute comunque. Alla data di fine l'iscrizione riprende da sola.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level, Origin};
use crate::permissions::ENROLLMENT_WRITE;
use crate::tenancy::begin;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SuspensionInput {
    pub starts_on: NaiveDate,
    /// Fine prevista; senza, si riprende a mano.
    #[serde(default)]
    pub ends_on: Option<NaiveDate>,
    pub reason: String,
    /// `shift`, `due` o `reduce`; assente = la politica dell'offerta (predefinito `shift`).
    #[serde(default)]
    pub effect: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Suspended {
    pub effect: String,
    /// Rate toccate (spostate o annullate).
    pub installments: usize,
}

/// Sospende un'iscrizione che ha il posto. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{id}/suspension", tag = "offers", params(("id" = Uuid, Path)),
    request_body = SuspensionInput, security(("session" = [])),
    responses((status = 200, body = Suspended), (status = 400, body = ErrorBody, description = "`enrollment.suspension_invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn suspend(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<SuspensionInput>,
) -> Result<Json<Suspended>, AppError> {
    let invalid = |d: &str| AppError::SuspensionInvalid(d.into());
    if s.reason.trim().is_empty() || s.ends_on.is_some_and(|e| e < s.starts_on) {
        return Err(invalid("motivo e date"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let (status, offer_policy, type_policy): (String, Option<Value>, Option<Value>) =
        sqlx::query_as(
            "select e.status, o.suspension_policy, t.suspension_policy
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where e.id = $1 for update of e",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    if ![
        "active",
        "pending_payment",
        "pending_approval",
        "pending_signature",
        "trial",
    ]
    .contains(&status.as_str())
    {
        return Err(invalid("solo un'iscrizione che ha il posto si sospende"));
    }
    let at = |level| Origin {
        level,
        id: None,
        name: String::new(),
    };
    let policy = levels::resolve([
        (at(Level::OfferType), type_policy),
        (at(Level::Offer), offer_policy),
    ])
    .value;
    let effect = s
        .effect
        .clone()
        .or_else(|| {
            policy
                .get("effect")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "shift".into());
    if !["shift", "due", "reduce"].contains(&effect.as_str()) {
        return Err(invalid("effetto: shift, due o reduce"));
    }
    if effect == "shift" && s.ends_on.is_none() {
        return Err(invalid("per spostare le rate serve la data di fine"));
    }
    sqlx::query(
        "insert into enrollment_suspension (enrollment_id, starts_on, ends_on, reason, effect, previous_status)
         values ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(s.starts_on)
    .bind(s.ends_on)
    .bind(s.reason.trim())
    .bind(&effect)
    .bind(&status)
    .execute(&mut *tx)
    .await?;
    sqlx::query("update enrollment set status = 'suspended' where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let touched = apply(
        &mut tx,
        &current,
        id,
        s.starts_on,
        s.ends_on,
        &effect,
        s.reason.trim(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(Suspended {
        effect,
        installments: touched,
    }))
}

/// Effetto sulle rate non pagate che scadono da `starts_on` (fino a `ends_on` per la riduzione).
async fn apply(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    enrollment: Uuid,
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    effect: &str,
    reason: &str,
) -> Result<usize, AppError> {
    if effect == "due" {
        return Ok(0);
    }
    let unpaid: Vec<(Uuid, Uuid, NaiveDate, i64)> = sqlx::query_as(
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
    .fetch_all(&mut *conn)
    .await?;
    let shift = ends_on
        .map(|e| e - starts_on + Duration::days(1))
        .unwrap_or_default();
    for (id, charge, due, amount) in &unpaid {
        sqlx::query(
            "update installment set cancelled_at = now(), cancel_reason = $2 where id = $1",
        )
        .bind(id)
        .bind(format!("Sospensione: {reason}"))
        .execute(&mut *conn)
        .await?;
        if effect == "shift" {
            let next: i16 = sqlx::query_scalar(
                "select (coalesce(max(seq), 0) + 1)::smallint from installment where charge_id = $1",
            )
            .bind(charge)
            .fetch_one(&mut *conn)
            .await?;
            sqlx::query("insert into installment (charge_id, seq, due_date, amount_cents) values ($1, $2, $3, $4)")
                .bind(charge)
                .bind(next)
                .bind(*due + shift)
                .bind(amount)
                .execute(&mut *conn)
                .await?;
        }
    }
    if effect == "reduce" {
        // una rettifica per addebito: somma delle rate = listino + rettifiche
        let mut by_charge: Vec<(Uuid, i64)> = vec![];
        for (_, charge, _, amount) in &unpaid {
            match by_charge.iter_mut().find(|(c, _)| c == charge) {
                Some((_, total)) => *total += amount,
                None => by_charge.push((*charge, *amount)),
            }
        }
        for (charge, total) in by_charge {
            sqlx::query(
                "insert into charge_adjustment (charge_id, kind, amount_cents, reason, created_by_account_id)
                 values ($1, 'suspension', $2, $3, $4)",
            )
            .bind(charge)
            .bind(-total)
            .bind(format!("Sospensione: {reason}"))
            .bind(current.id)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(unpaid.len())
}

async fn resume_in(conn: &mut PgConnection, enrollment: Uuid) -> Result<bool, AppError> {
    let previous: Option<String> = sqlx::query_scalar(
        "update enrollment_suspension set resumed_at = now(), ends_on = coalesce(ends_on, current_date)
         where enrollment_id = $1 and resumed_at is null returning previous_status",
    )
    .bind(enrollment)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(previous) = previous else {
        return Ok(false);
    };
    sqlx::query("update enrollment set status = $2 where id = $1 and status = 'suspended'")
        .bind(enrollment)
        .bind(previous)
        .execute(&mut *conn)
        .await?;
    Ok(true)
}

/// Riprende a mano un'iscrizione sospesa. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{id}/resume", tag = "offers", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn resume(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    if !resume_in(&mut tx, id).await? {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Riprende le iscrizioni la cui sospensione è finita, ente per ente. Restituisce quante.
pub async fn resume_due(pool: &PgPool) -> Result<usize, AppError> {
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let today = crate::tenancy::today_offline();
    let mut resumed = 0;
    for tenant in tenants {
        let one = async {
            let mut tx = begin(pool, tenant).await?;
            let due: Vec<Uuid> = sqlx::query_scalar(
                "select enrollment_id from enrollment_suspension where resumed_at is null and ends_on < $1",
            )
            .bind(today)
            .fetch_all(&mut *tx)
            .await?;
            for enrollment in due {
                if resume_in(&mut tx, enrollment).await? {
                    resumed += 1;
                }
            }
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "ripresa delle iscrizioni sospese", one);
    }
    Ok(resumed)
}
