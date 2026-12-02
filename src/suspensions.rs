//! Sospensione dell'iscrizione (analisi M5): infortunio, malattia, gravidanza, assenza lunga. Lo
//! stato diventa `suspended` (il posto resta occupato) e le rate non pagate seguono la politica
//! dell'offerta o del tipo di offerta: spostate in avanti della durata, ridotte (annullate quelle del
//! periodo, con una rettifica) o dovute comunque. Alla data di fine l'iscrizione riprende da sola.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{Duration, NaiveDate};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level, Origin};
use crate::models::{Enrollment, EnrollmentPolicy, EnrollmentSuspension, Offer, OfferType};
use crate::support::time::from_naive;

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
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<SuspensionInput>,
) -> Result<Json<Suspended>, AppError> {
    let invalid = |d: &str| AppError::SuspensionInvalid(d.into());
    if s.reason.trim().is_empty() || s.ends_on.is_some_and(|e| e < s.starts_on) {
        return Err(invalid("motivo e date"));
    }
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let mut enrollment = Enrollment::query()
        .filter(Enrollment::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let status = enrollment.status.clone();
    let offer = Offer::find_or_fail(enrollment.offer_id).await?;
    let type_policy = match offer.offer_type_id {
        Some(t) => OfferType::find(t).await?.and_then(|t| t.suspension_policy),
        None => None,
    };
    let offer_policy = offer.suspension_policy;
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
    create!(EnrollmentSuspension {
        enrollment_id: id,
        starts_on: from_naive(s.starts_on),
        ends_on: s.ends_on.map(from_naive),
        reason: s.reason.trim(),
        effect: &effect,
        previous_status: &status,
    })
    .await?;
    update!(enrollment {
        status: "suspended",
    })
    .await?;
    let touched = apply(
        &current,
        id,
        s.starts_on,
        s.ends_on,
        &effect,
        s.reason.trim(),
    )
    .await?;
    Ok(Json(Suspended {
        effect,
        installments: touched,
    }))
}

/// Effetto sulle rate non pagate che scadono da `starts_on` (fino a `ends_on` per la riduzione).
async fn apply(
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
    // SQL: rate senza incassi validi (`not exists` su ripartizioni e incassi), bloccate con `for update of`
    let unpaid: Vec<(Uuid, Uuid, NaiveDate, i64)> = crate::sql::query(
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
    .bind(effect).all()
    .await?;
    let shift = ends_on
        .map(|e| e - starts_on + Duration::days(1))
        .unwrap_or_default();
    for (id, charge, due, amount) in &unpaid {
        crate::transfers::cancel_installment(*id, &format!("Sospensione: {reason}")).await?;
        if effect == "shift" {
            let next = crate::transfers::next_seq(*charge).await?;
            db::table("installment")
                .insert(values! {
                    charge_id: *charge,
                    seq: next,
                    due_date: from_naive(*due + shift),
                    amount_cents: *amount,
                })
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
            db::table("charge_adjustment")
                .insert(values! {
                    charge_id: charge,
                    kind: "suspension",
                    amount_cents: -total,
                    reason: format!("Sospensione: {reason}"),
                    created_by_account_id: current.id,
                })
                .await?;
        }
    }
    Ok(unpaid.len())
}

async fn resume_in(enrollment: Uuid) -> Result<bool, AppError> {
    // bloccata: con due riprese insieme la seconda aspetta e non la trova più aperta
    let suspension = EnrollmentSuspension::query()
        .filter(EnrollmentSuspension::enrollment_id.eq(enrollment))
        .filter(EnrollmentSuspension::resumed_at.is_null())
        .lock_for_update()
        .first()
        .await?;
    let Some(mut suspension) = suspension else {
        return Ok(false);
    };
    let ends_on = match suspension.ends_on {
        Some(day) => day,
        None => from_naive(crate::tenancy::today().await?),
    };
    update!(suspension {
        resumed_at: laravel::now(),
        ends_on,
    })
    .await?;
    let suspended = Enrollment::query()
        .filter(Enrollment::id.eq(enrollment) & Enrollment::status.eq("suspended"));
    update!(suspended {
        status: suspension.previous_status,
    })
    .await?;
    Ok(true)
}

/// Riprende a mano un'iscrizione sospesa. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{id}/resume", tag = "offers", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn resume(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    if !resume_in(id).await? {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Riprende le iscrizioni la cui sospensione è finita, ente per ente. Restituisce quante.
pub async fn resume_due() -> Result<usize, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let today = crate::tenancy::today_offline();
    let mut resumed = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let due = EnrollmentSuspension::query()
                .filter(EnrollmentSuspension::resumed_at.is_null())
                .filter(EnrollmentSuspension::ends_on.lt(from_naive(today)))
                .pluck(EnrollmentSuspension::enrollment_id)
                .await?;
            for enrollment in due {
                if resume_in(enrollment).await? {
                    resumed += 1;
                }
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "ripresa delle iscrizioni sospese", one);
    }
    Ok(resumed)
}
