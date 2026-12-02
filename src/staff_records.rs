//! Registri dello staff (analisi M11): rimborsi spese (documentati o autocertificati) approvati
//! dal tesoriere e pagati nella distinta dei compensi; polizze con cosa coprono e la copertura
//! dei volontari (il registro è l'esportazione dei rapporti); soglie del lavoro sportivo (5.000 e 15.000 € l'anno, compresi i compensi
//! dichiarati presso altri enti) come avvisi, mai blocchi [S].

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::NaiveDate;
use laravel::auth::Authorizable as _;
use laravel::db::{self, values};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, StaffPolicy};
use crate::permissions::{PERSON_READ, has};
use crate::support::time::{from_naive, to_naive};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::StaffInvalid(why.into())
}

#[derive(Serialize, utoipa::ToSchema)]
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

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ClaimQuery {
    pub status: Option<String>,
    pub person_id: Option<Uuid>,
}

/// I rimborsi spese. Permesso `person.read`, oppure i propri.
#[utoipa::path(get, path = "/expense-claims", tag = "staff", params(ClaimQuery), security(("session" = [])),
    responses((status = 200, body = Vec<ExpenseClaim>)))]
pub async fn claims(
    current: CurrentAccount,
    Query(q): Query<ClaimQuery>,
) -> Result<Json<Vec<ExpenseClaim>>, AppError> {
    // senza permesso si vedono solo i propri
    let person = if has(current.id, PERSON_READ).await? {
        q.person_id
    } else {
        Some(current.person_id)
    };
    use models::ExpenseClaim as Claim;
    let rows = Claim::query()
        .filter(q.status.as_deref().map(|s| Claim::status.eq(s)))
        .filter(person.map(|p| Claim::person_id.eq(p)))
        .order_by(db::raw!("status = 'submitted'").desc())
        .order_by(Claim::incurred_on.desc())
        .with(Claim::person)
        .get()
        .await?
        .into_iter()
        .map(|c| ExpenseClaim {
            person_name: format!("{} {}", c.person.first_name, c.person.last_name),
            id: c.id,
            legal_entity_id: c.legal_entity_id,
            person_id: c.person_id,
            kind: c.kind,
            description: c.description,
            amount_cents: c.amount_cents,
            incurred_on: to_naive(c.incurred_on),
            status: c.status,
            rejection_reason: c.rejection_reason,
            paid: c.payout_batch_id.is_some(),
        })
        .collect();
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
#[utoipa::path(post, path = "/persons/{person}/expense-claims", tag = "staff", params(("person" = Uuid, Path)),
    request_body = ClaimInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn submit(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(c): Json<ClaimInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    if !["documented", "self_certified"].contains(&c.kind.as_str())
        || c.description.trim().is_empty()
        || c.amount_cents <= 0
        || c.incurred_on > crate::tenancy::today_offline()
    {
        return Err(invalid("tipo, descrizione, importo e data della spesa"));
    }
    current.authorize(StaffPolicy::edit_person, &person).await?;
    let id = create!(models::ExpenseClaim {
        legal_entity_id: c.legal_entity_id,
        person_id: person,
        kind: &c.kind,
        description: c.description.trim(),
        amount_cents: c.amount_cents,
        incurred_on: from_naive(c.incurred_on),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ClaimDecision {
    pub approve: bool,
    /// Obbligatorio per respingere.
    pub reason: Option<String>,
}

/// Approva o respinge un rimborso; approvato, entra nella prossima distinta. Permesso
/// `payout.manage`.
#[utoipa::path(post, path = "/expense-claims/{expense_claim}/decision", tag = "staff", params(("expense_claim" = Uuid, Path)),
    request_body = ClaimDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn decide(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(d): Json<ClaimDecision>,
) -> Result<StatusCode, AppError> {
    let reason = d.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if !d.approve && reason.is_none() {
        return Err(invalid("il motivo per respingere"));
    }
    current.authorize(StaffPolicy::pay, ()).await?;
    use models::ExpenseClaim as Claim;
    let done = update!(Claim::query().filter(Claim::id.eq(id) & Claim::status.eq("submitted")) {
        status: if d.approve { "approved" } else { "rejected" },
        rejection_reason: reason,
        decided_by_account_id: current.id,
        decided_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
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
pub async fn policies(current: CurrentAccount) -> Result<Json<Vec<InsurancePolicy>>, AppError> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: `covers` è un `text[]`, che i modelli non hanno
    let rows = crate::sql::query(
        "select id, legal_entity_id, insurer, number, covers, valid_from, valid_to, note,
                valid_to < current_date + 30 as expiring
         from insurance_policy order by valid_to desc",
    )
    .all()
    .await?;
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
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn add_policy(
    current: CurrentAccount,
    Json(p): Json<InsurancePolicyInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(StaffPolicy::manage, ()).await?;
    // SQL: `covers` è un `text[]`, che i modelli e il query builder non scrivono
    let id: Uuid = crate::sql::query(
        "insert into insurance_policy (legal_entity_id, insurer, number, covers, valid_from, valid_to, note)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(p.legal_entity_id)
    .bind(p.insurer.trim())
    .bind(p.number.trim())
    .bind(&p.covers)
    .bind(p.valid_from)
    .bind(p.valid_to)
    .bind(p.note.as_deref().map(str::trim).filter(|n| !n.is_empty())).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => {
            invalid("compagnia, numero, coperture e periodo")
        }
        _ => e.into(),
    })?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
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
    current: CurrentAccount,
) -> Result<Json<VolunteerCoverage>, AppError> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: `union all` con `count(distinct)` e la ricerca nel `text[]` delle coperture
    let (volunteers, insured): (i64, bool) = crate::sql::query(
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
    ).one()
    .await?;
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
    current: CurrentAccount,
    Query(q): Query<YearQuery>,
) -> Result<Json<Vec<ThresholdRow>>, AppError> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: somme con `filter` per anno e la dichiarazione in sottoquery, raggruppate per persona
    let rows: Vec<(Uuid, String, i64, Option<i64>)> = crate::sql::query(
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
    .bind(q.year).all()
    .await?;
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
#[utoipa::path(put, path = "/persons/{person}/compensation-declaration", tag = "staff", params(("person" = Uuid, Path)),
    request_body = DeclarationInput, security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn declare(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(d): Json<DeclarationInput>,
) -> Result<StatusCode, AppError> {
    if d.other_entities_cents < 0 || !(2000..=2100).contains(&d.year) {
        return Err(invalid("anno e importo"));
    }
    current.authorize(StaffPolicy::edit_person, &person).await?;
    db::table("compensation_declaration")
        .upsert(
            values! {
                person_id: person,
                year: d.year,
                other_entities_cents: d.other_entities_cents,
            },
            ["tenant_id", "person_id", "year"],
            values! {
                other_entities_cents: db::excluded("other_entities_cents"),
                declared_on: db::raw!("current_date"),
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
