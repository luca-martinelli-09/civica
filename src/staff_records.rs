//! Registri dello staff (analisi M11): rimborsi spese (documentati o autocertificati) approvati
//! dal tesoriere e pagati nella distinta dei compensi; polizze con cosa coprono e la copertura
//! dei volontari (il registro è l'esportazione dei rapporti); soglie del lavoro sportivo (5.000 e 15.000 € l'anno, compresi i compensi
//! dichiarati presso altri enti) come avvisi, mai blocchi [S].

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PAYOUT_MANAGE, PERSON_READ, STAFF_MANAGE, has};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::StaffInvalid(why.into())
}

/// Lo staff o la persona stessa.
async fn may_edit(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    person: Uuid,
) -> Result<(), AppError> {
    if person == current.person_id || has(conn, current.id, STAFF_MANAGE).await? {
        Ok(())
    } else {
        Err(AppError::Forbidden(STAFF_MANAGE))
    }
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ExpenseClaim {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    /// `documented` o `self_certified`.
    pub kind: String,
    pub description: String,
    pub amount_cents: i64,
    pub incurred_on: NaiveDate,
    /// `submitted`, `approved`, `rejected`.
    pub status: String,
    pub rejection_reason: Option<String>,
    pub paid: bool,
}

const CLAIMS: &str = "select c.id, c.legal_entity_id, c.person_id, p.first_name || ' ' || p.last_name as person_name,
        c.kind, c.description, c.amount_cents, c.incurred_on, c.status, c.rejection_reason,
        c.payout_batch_id is not null as paid
     from expense_claim c join person p on p.tenant_id = c.tenant_id and p.id = c.person_id";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ClaimQuery {
    pub status: Option<String>,
    pub person_id: Option<Uuid>,
}

/// I rimborsi spese. Permesso `person.read`, oppure i propri.
#[utoipa::path(get, path = "/expense-claims", tag = "staff", params(ClaimQuery), security(("session" = [])),
    responses((status = 200, body = Vec<ExpenseClaim>)))]
pub async fn claims(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ClaimQuery>,
) -> Result<Json<Vec<ExpenseClaim>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    // senza permesso si vedono solo i propri
    let person = if has(&mut tx, current.id, PERSON_READ).await? {
        q.person_id
    } else {
        Some(current.person_id)
    };
    let rows = sqlx::query_as(&format!(
        "{CLAIMS} where ($1::text is null or c.status = $1) and ($2::uuid is null or c.person_id = $2)
         order by c.status = 'submitted' desc, c.incurred_on desc"
    ))
    .bind(&q.status)
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ClaimInput {
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub description: String,
    pub amount_cents: i64,
    pub incurred_on: NaiveDate,
}

/// Chiede un rimborso spese. Lo staff o la persona stessa.
#[utoipa::path(post, path = "/persons/{id}/expense-claims", tag = "staff", params(("id" = Uuid, Path)),
    request_body = ClaimInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn submit(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(c): Json<ClaimInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if !["documented", "self_certified"].contains(&c.kind.as_str())
        || c.description.trim().is_empty()
        || c.amount_cents <= 0
        || c.incurred_on > crate::tenancy::today_offline()
    {
        return Err(invalid("tipo, descrizione, importo e data della spesa"));
    }
    let mut tx = current.begin(&state.pool).await?;
    may_edit(&mut tx, &current, person).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into expense_claim (legal_entity_id, person_id, kind, description, amount_cents, incurred_on, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(c.legal_entity_id)
    .bind(person)
    .bind(&c.kind)
    .bind(c.description.trim())
    .bind(c.amount_cents)
    .bind(c.incurred_on)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ClaimDecision {
    pub approve: bool,
    /// Obbligatorio per respingere.
    pub reason: Option<String>,
}

/// Approva o respinge un rimborso; approvato, entra nella prossima distinta. Permesso
/// `payout.manage`.
#[utoipa::path(post, path = "/expense-claims/{id}/decision", tag = "staff", params(("id" = Uuid, Path)),
    request_body = ClaimDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn decide(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(d): Json<ClaimDecision>,
) -> Result<StatusCode, AppError> {
    let reason = d.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if !d.approve && reason.is_none() {
        return Err(invalid("il motivo per respingere"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYOUT_MANAGE).await?;
    let done = sqlx::query(
        "update expense_claim set status = $2, rejection_reason = $3, decided_by_account_id = $4, decided_at = now()
         where id = $1 and status = 'submitted'",
    )
    .bind(id)
    .bind(if d.approve { "approved" } else { "rejected" })
    .bind(reason)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InsurancePolicy {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub insurer: String,
    pub number: String,
    pub covers: Vec<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub note: Option<String>,
    /// Scade entro 30 giorni o è scaduta.
    pub expiring: bool,
}

/// Le polizze dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/insurance-policies", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<InsurancePolicy>)))]
pub async fn policies(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<InsurancePolicy>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select id, legal_entity_id, insurer, number, covers, valid_from, valid_to, note,
                valid_to < current_date + 30 as expiring
         from insurance_policy order by valid_to desc",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct InsurancePolicyInput {
    pub legal_entity_id: Uuid,
    pub insurer: String,
    pub number: String,
    /// `volunteers`, `members`, `activities`, `third_party`.
    pub covers: Vec<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub note: Option<String>,
}

/// Registra una polizza. Permesso `staff.manage`.
#[utoipa::path(post, path = "/insurance-policies", tag = "staff", request_body = InsurancePolicyInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn add_policy(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(p): Json<InsurancePolicyInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STAFF_MANAGE).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into insurance_policy (legal_entity_id, insurer, number, covers, valid_from, valid_to, note)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(p.legal_entity_id)
    .bind(p.insurer.trim())
    .bind(p.number.trim())
    .bind(&p.covers)
    .bind(p.valid_from)
    .bind(p.valid_to)
    .bind(p.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_check_violation() => {
            invalid("compagnia, numero, coperture e periodo")
        }
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct VolunteerCoverage {
    /// Persone con un rapporto da volontario (codice `volontario`) o un incarico da volontario
    /// in corso oggi.
    pub volunteers: i64,
    /// Una polizza valida oggi copre i volontari.
    pub insured: bool,
}

/// Se i volontari di oggi sono coperti da una polizza: l'avviso sta con le polizze, perché i
/// volontari vanno assicurati (art. 18 CTS). Permesso `person.read`.
#[utoipa::path(get, path = "/volunteer-coverage", tag = "staff", security(("session" = [])),
    responses((status = 200, body = VolunteerCoverage)))]
pub async fn volunteer_coverage(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<VolunteerCoverage>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let (volunteers, insured): (i64, bool) = sqlx::query_as(
        "select (select count(distinct person_id) from (
                    select r.person_id from person_relationship r
                    join relationship_type t on t.tenant_id = r.tenant_id and t.id = r.relationship_type_id
                    where t.code = 'volontario' and r.valid_from <= current_date
                      and (r.valid_to is null or r.valid_to >= current_date)
                    union all
                    select g.person_id from engagement g
                    where g.classification = 'volunteer' and g.valid_from <= current_date
                      and (g.valid_to is null or g.valid_to >= current_date)) v),
                exists (select 1 from insurance_policy where 'volunteers' = any(covers)
                        and valid_from <= current_date and valid_to >= current_date)",
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(VolunteerCoverage {
        volunteers,
        insured,
    }))
}

/// Soglie del lavoro sportivo (D.Lgs. 36/2021): sopra 5.000 € i contributi, sopra 15.000 € le
/// imposte. Da far rivedere a un commercialista [S].
pub const THRESHOLDS: [i64; 2] = [500_000, 1_500_000];

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ThresholdRow {
    pub person_id: Uuid,
    pub person_name: String,
    /// Compensi di lavoro sportivo da questo ente nell'anno.
    pub ours_cents: i64,
    /// Dichiarati dal collaboratore presso altri enti.
    pub others_cents: i64,
    pub declared: bool,
    pub total_cents: i64,
    /// La soglia superata (5.000 o 15.000 €), se c'è.
    pub crossed_cents: Option<i64>,
    /// La prossima soglia è a meno del 20%.
    pub near_cents: Option<i64>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    pub year: i32,
}

/// I collaboratori del lavoro sportivo con i compensi dell'anno rispetto alle soglie: avvisi per
/// chi è vicino o oltre, nessun blocco. Permesso `person.read`.
#[utoipa::path(get, path = "/staff-thresholds", tag = "staff", params(YearQuery), security(("session" = [])),
    responses((status = 200, body = Vec<ThresholdRow>)))]
pub async fn thresholds(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<YearQuery>,
) -> Result<Json<Vec<ThresholdRow>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows: Vec<(Uuid, String, i64, Option<i64>)> = sqlx::query_as(
        "select g.person_id, p.first_name || ' ' || p.last_name,
                coalesce(sum(c.amount_cents) filter (where extract(year from c.period_end) = $1), 0)::bigint,
                (select d.other_entities_cents from compensation_declaration d where d.person_id = g.person_id and d.year = $1)
         from engagement g join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         left join compensation c on c.tenant_id = g.tenant_id and c.engagement_id = g.id
         where g.classification = 'sport_work'
           and g.valid_from <= make_date($1, 12, 31) and (g.valid_to is null or g.valid_to >= make_date($1, 1, 1))
         group by g.person_id, p.first_name, p.last_name
         order by p.last_name, p.first_name",
    )
    .bind(q.year)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(
        rows.into_iter()
            .map(|(person_id, person_name, ours, others)| {
                let total = ours + others.unwrap_or(0);
                let crossed = THRESHOLDS.iter().rev().find(|t| total > **t).copied();
                let next = THRESHOLDS.iter().find(|t| total <= **t).copied();
                ThresholdRow {
                    person_id,
                    person_name,
                    ours_cents: ours,
                    others_cents: others.unwrap_or(0),
                    declared: others.is_some(),
                    total_cents: total,
                    crossed_cents: crossed,
                    near_cents: next.filter(|t| total * 10 >= t * 8),
                }
            })
            .collect(),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DeclarationInput {
    pub year: i16,
    pub other_entities_cents: i64,
}

/// Il collaboratore dichiara i compensi di lavoro sportivo ricevuti da altri enti nell'anno.
/// Lo staff o la persona stessa.
#[utoipa::path(put, path = "/persons/{id}/compensation-declaration", tag = "staff", params(("id" = Uuid, Path)),
    request_body = DeclarationInput, security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn declare(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(d): Json<DeclarationInput>,
) -> Result<StatusCode, AppError> {
    if d.other_entities_cents < 0 || !(2000..=2100).contains(&d.year) {
        return Err(invalid("anno e importo"));
    }
    let mut tx = current.begin(&state.pool).await?;
    may_edit(&mut tx, &current, person).await?;
    sqlx::query(
        "insert into compensation_declaration (person_id, year, other_entities_cents) values ($1, $2, $3)
         on conflict (tenant_id, person_id, year) do update
         set other_entities_cents = excluded.other_entities_cents, declared_on = current_date",
    )
    .bind(person)
    .bind(d.year)
    .bind(d.other_entities_cents)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
