//! Staff (analisi M11, schema §5.12): incarichi con inquadramento, ruolo dall'elenco
//! `staff_roles`, periodo e compenso; lettera d'incarico dal modello `lettera-incarico` con la
//! presa visione nel portale; compensi di un periodo calcolati dal registro (lezioni e minuti
//! svolti); IBAN del collaboratore cifrato, valido per i bonifici solo dopo la verifica del
//! tesoriere (che non è chi l'ha inserito); distinta SEPA dei bonifici (pain.001).

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PAYOUT_MANAGE, PERSON_READ, STAFF_MANAGE, has};

const IBAN_CONTEXT: &str = "payee_bank_account.iban";

fn invalid(why: impl Into<String>) -> AppError {
    AppError::StaffInvalid(why.into())
}

const ROLES: [(&str, &str); 4] = [
    ("teacher", "Insegnante"),
    ("coach", "Allenatore"),
    ("conductor", "Maestro direttore"),
    ("assistant", "Assistente"),
];

async fn ensure_roles(conn: &mut PgConnection, locale: &str) -> Result<(), AppError> {
    let list: Option<Uuid> = sqlx::query_scalar(
        "insert into option_list (code, name_i18n) values ('staff_roles', jsonb_build_object($1::text, 'Ruoli dello staff'))
         on conflict (tenant_id, code) do nothing returning id",
    )
    .bind(locale)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(list) = list {
        for (sort, (code, label)) in ROLES.iter().enumerate() {
            sqlx::query(
                "insert into option_item (option_list_id, code, label_i18n, sort) values ($1, $2, jsonb_build_object($3::text, $4::text), $5)",
            )
            .bind(list)
            .bind(code)
            .bind(locale)
            .bind(label)
            .bind(sort as i32)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Engagement {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub section_id: Uuid,
    pub section_name: String,
    pub legal_entity_id: Uuid,
    /// `volunteer`, `sport_work`, `occasional`, `employee`, `vat`.
    pub classification: String,
    pub role: String,
    pub role_label: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    #[schema(value_type = Option<Object>)]
    pub rate: Option<Value>,
    pub letter_document_id: Option<Uuid>,
    pub letter_acknowledged_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
}

const ENGAGEMENTS: &str = "select g.id, g.person_id, p.first_name || ' ' || p.last_name as person_name, g.section_id,
        coalesce(u.name_i18n ->> $1, u.name_i18n ->> 'it') as section_name, u.legal_entity_id, g.classification, g.role,
        coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
                  join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                  where l.code = 'staff_roles' and i.code = g.role), g.role) as role_label,
        g.valid_from, g.valid_to, g.rate, g.letter_document_id, g.letter_acknowledged_at, g.note
     from engagement g
     join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
     join section u on u.tenant_id = g.tenant_id and u.id = g.section_id";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct EngagementQuery {
    pub person_id: Option<Uuid>,
}

/// Gli incarichi, quelli in corso per primi. Permesso `person.read`.
#[utoipa::path(get, path = "/engagements", tag = "staff", params(EngagementQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Engagement>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EngagementQuery>,
) -> Result<Json<Vec<Engagement>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{ENGAGEMENTS} where $2::uuid is null or g.person_id = $2
         order by g.valid_to is not null and g.valid_to < current_date, p.last_name, p.first_name"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.person_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct EngagementInput {
    pub person_id: Uuid,
    pub section_id: Uuid,
    pub classification: String,
    pub role: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    #[schema(value_type = Option<Object>)]
    pub rate: Option<Value>,
    pub note: Option<String>,
}

async fn check(conn: &mut PgConnection, locale: &str, e: &EngagementInput) -> Result<(), AppError> {
    if !["volunteer", "sport_work", "occasional", "employee", "vat"]
        .contains(&e.classification.as_str())
        || e.valid_to.is_some_and(|t| t < e.valid_from)
    {
        return Err(invalid("inquadramento e periodo"));
    }
    if let Some(rate) = &e.rate
        && !rate.is_null()
        && !(["hourly", "per_lesson", "flat"].contains(&rate["kind"].as_str().unwrap_or_default())
            && rate["amount_cents"].as_i64().is_some_and(|a| a >= 0))
    {
        return Err(invalid(
            "compenso: orario, per lezione o forfettario, con l'importo",
        ));
    }
    ensure_roles(conn, locale).await?;
    if !crate::inventory::in_list(conn, "staff_roles", &e.role).await? {
        return Err(invalid("ruolo fuori dall'elenco"));
    }
    Ok(())
}

/// Nuovo incarico. Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements", tag = "staff", request_body = EngagementInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody, description = "`staff.invalid`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(e): Json<EngagementInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STAFF_MANAGE).await?;
    check(&mut tx, &current.tenant.default_locale, &e).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into engagement (person_id, section_id, classification, role, valid_from, valid_to, rate, note)
         values ($1, $2, $3, $4, $5, $6, $7, $8) returning id",
    )
    .bind(e.person_id)
    .bind(e.section_id)
    .bind(&e.classification)
    .bind(&e.role)
    .bind(e.valid_from)
    .bind(e.valid_to)
    .bind(e.rate.as_ref().filter(|r| !r.is_null()))
    .bind(e.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Modifica un incarico. Permesso `staff.manage`.
#[utoipa::path(put, path = "/engagements/{id}", tag = "staff", params(("id" = Uuid, Path)), request_body = EngagementInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(e): Json<EngagementInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STAFF_MANAGE).await?;
    check(&mut tx, &current.tenant.default_locale, &e).await?;
    let done = sqlx::query(
        "update engagement set person_id = $2, section_id = $3, classification = $4, role = $5, valid_from = $6,
                valid_to = $7, rate = $8, note = $9 where id = $1",
    )
    .bind(id)
    .bind(e.person_id)
    .bind(e.section_id)
    .bind(&e.classification)
    .bind(&e.role)
    .bind(e.valid_from)
    .bind(e.valid_to)
    .bind(e.rate.as_ref().filter(|r| !r.is_null()))
    .bind(e.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

fn classification_label(c: &str) -> &'static str {
    match c {
        "volunteer" => "volontario",
        "sport_work" => "lavoro sportivo",
        "occasional" => "prestazione occasionale",
        "employee" => "lavoro dipendente",
        _ => "lavoro autonomo con partita IVA",
    }
}

fn rate_label(rate: &Value) -> Option<String> {
    let amount = crate::bank_files::euros(rate["amount_cents"].as_i64()?).replace('.', ",");
    Some(match rate["kind"].as_str()? {
        "hourly" => format!("{amount} € l'ora"),
        "per_lesson" => format!("{amount} € a lezione"),
        _ => format!("{amount} € forfettari"),
    })
}

/// Emette la lettera d'incarico dal modello `lettera-incarico`: la presa visione si rifà da capo.
/// Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements/{id}/letter", tag = "staff", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 404, body = ErrorBody)))]
pub async fn letter(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STAFF_MANAGE).await?;
    let e: Engagement = sqlx::query_as(&format!("{ENGAGEMENTS} where g.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let extra = json!({"engagement": {
        "role": e.role_label, "classification": classification_label(&e.classification), "section": e.section_name,
        "valid_from": e.valid_from.to_string(), "valid_to": e.valid_to.map(|d| d.to_string()),
        "rate": e.rate.as_ref().and_then(rate_label),
    }});
    let doc = crate::document_templates::issue_with(
        &mut tx,
        &current,
        "lettera-incarico",
        e.person_id,
        extra,
    )
    .await?;
    sqlx::query("update engagement set letter_document_id = $2, letter_acknowledged_at = null where id = $1")
        .bind(id)
        .bind(doc)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::structure::Saved { id: doc }),
    ))
}

/// Gli incarichi di chi accede, con la lettera da leggere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/engagements", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Engagement>)))]
pub async fn portal(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Engagement>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let rows = sqlx::query_as(&format!(
        "{ENGAGEMENTS} where g.person_id = $2 and (g.valid_to is null or g.valid_to >= current_date) order by g.valid_from"
    ))
    .bind(&current.tenant.default_locale)
    .bind(current.person_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Presa visione della lettera d'incarico, dal portale di chi ha l'incarico. Basta l'accesso.
#[utoipa::path(post, path = "/portal/engagements/{id}/acknowledge", tag = "portal", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn acknowledge(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let done = sqlx::query(
        "update engagement set letter_acknowledged_at = now()
         where id = $1 and person_id = $2 and letter_document_id is not null and letter_acknowledged_at is null",
    )
    .bind(id)
    .bind(current.person_id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct Period {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CompensationPreview {
    /// Lezioni svolte e registrate nel periodo, nella sezione dell'incarico.
    pub lessons: i64,
    pub minutes: i64,
    /// Ore (tariffa oraria) o lezioni (per lezione); vuoto per il forfettario.
    pub units: Option<f64>,
    pub amount_cents: i64,
}

async fn preview_of(
    conn: &mut PgConnection,
    engagement: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<CompensationPreview, AppError> {
    let (rate, lessons, minutes): (Option<Value>, i64, i64) = sqlx::query_as(
        "select g.rate,
                count(o.id) filter (where o.state is not null and o.active),
                coalesce(sum(extract(epoch from o.ends_at - o.starts_at) / 60) filter (where o.state is not null and o.active), 0)::bigint
         from engagement g
         left join offer f on f.tenant_id = g.tenant_id and f.section_id = g.section_id
         left join occurrence o on o.tenant_id = f.tenant_id and o.offer_id = f.id and o.staff_person_id = g.person_id
              and (o.starts_at at time zone 'Europe/Rome')::date between greatest($2, g.valid_from) and least($3, coalesce(g.valid_to, $3))
         where g.id = $1
         group by g.rate",
    )
    .bind(engagement)
    .bind(from)
    .bind(to)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let rate = rate.unwrap_or(Value::Null);
    let amount = rate["amount_cents"].as_i64().unwrap_or(0);
    let (units, amount_cents) = match rate["kind"].as_str() {
        Some("hourly") => {
            let hours = minutes as f64 / 60.0;
            (Some(hours), (hours * amount as f64).round() as i64)
        }
        Some("per_lesson") => (Some(lessons as f64), lessons * amount),
        Some("flat") => (None, amount),
        _ => (None, 0),
    };
    Ok(CompensationPreview {
        lessons,
        minutes,
        units,
        amount_cents,
    })
}

/// Il compenso di un periodo calcolato dal registro, da controllare prima di salvarlo.
/// Permesso `staff.manage`.
#[utoipa::path(get, path = "/engagements/{id}/compensation-preview", tag = "staff", params(("id" = Uuid, Path), Period),
    security(("session" = [])), responses((status = 200, body = CompensationPreview)))]
pub async fn preview(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(p): Query<Period>,
) -> Result<Json<CompensationPreview>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STAFF_MANAGE).await?;
    let out = preview_of(&mut tx, id, p.from, p.to).await?;
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CompensationInput {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    /// Assente = quello calcolato dal registro.
    pub amount_cents: Option<i64>,
}

/// Registra il compenso di un periodo (una volta per periodo). Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements/{id}/compensations", tag = "staff", params(("id" = Uuid, Path)),
    request_body = CompensationInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn compensate(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<CompensationInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if c.period_end < c.period_start || c.amount_cents.is_some_and(|a| a < 0) {
        return Err(invalid("periodo e importo"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STAFF_MANAGE).await?;
    let p = preview_of(&mut tx, id, c.period_start, c.period_end).await?;
    let saved: Uuid = sqlx::query_scalar(
        "insert into compensation (engagement_id, period_start, period_end, units, amount_cents, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(id)
    .bind(c.period_start)
    .bind(c.period_end)
    .bind(p.units.map(|u| (u * 100.0).round() / 100.0))
    .bind(c.amount_cents.unwrap_or(p.amount_cents))
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => invalid("compenso del periodo già registrato"),
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::structure::Saved { id: saved }),
    ))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Compensation {
    pub id: Uuid,
    pub engagement_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub amount_cents: i64,
    pub payout_batch_id: Option<Uuid>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct CompensationQuery {
    /// Solo quelli non ancora in una distinta.
    #[serde(default)]
    pub unpaid: bool,
    pub person_id: Option<Uuid>,
}

/// I compensi registrati. Permesso `person.read`.
#[utoipa::path(get, path = "/compensations", tag = "staff", params(CompensationQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Compensation>)))]
pub async fn compensations(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<CompensationQuery>,
) -> Result<Json<Vec<Compensation>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select c.id, c.engagement_id, g.person_id, p.first_name || ' ' || p.last_name as person_name,
                c.period_start, c.period_end, c.amount_cents, c.payout_batch_id
         from compensation c join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         where (not $1 or c.payout_batch_id is null) and ($2::uuid is null or g.person_id = $2)
         order by c.period_end desc, p.last_name",
    )
    .bind(q.unpaid)
    .bind(q.person_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PayeeAccount {
    pub id: Uuid,
    pub iban_last4: String,
    pub holder_name: String,
    pub valid_from: NaiveDate,
    pub verified_at: Option<DateTime<Utc>>,
    /// Inserito da chi accede: lui non può verificarlo.
    pub entered_by_me: bool,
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

/// Il conto valido del collaboratore (solo le ultime cifre). Lo staff o la persona stessa.
#[utoipa::path(get, path = "/persons/{id}/payee-account", tag = "staff", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Option<PayeeAccount>)))]
pub async fn payee_account(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Option<PayeeAccount>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    may_edit(&mut tx, &current, person).await?;
    let row = sqlx::query_as(
        "select id, iban_last4, holder_name, valid_from, verified_at, entered_by_account_id is not distinct from $2 as entered_by_me
         from payee_bank_account where person_id = $1 and valid_to is null",
    )
    .bind(person)
    .bind(current.id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(row))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PayeeInput {
    pub iban: String,
    pub holder_name: String,
}

/// Nuovo IBAN del collaboratore: sostituisce il precedente e non vale per i bonifici finché il
/// tesoriere non lo verifica. Lo staff o la persona stessa.
#[utoipa::path(post, path = "/persons/{id}/payee-account", tag = "staff", params(("id" = Uuid, Path)),
    request_body = PayeeInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn set_payee_account(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(p): Json<PayeeInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let iban = crate::bank_files::iban(&p.iban).ok_or_else(|| invalid("IBAN non valido"))?;
    if p.holder_name.trim().is_empty() {
        return Err(invalid("intestatario"));
    }
    let mut tx = current.begin(&state.pool).await?;
    may_edit(&mut tx, &current, person).await?;
    sqlx::query("update payee_bank_account set valid_to = current_date where person_id = $1 and valid_to is null")
        .bind(person)
        .execute(&mut *tx)
        .await?;
    let enc = crypto::encrypt(
        &mut tx,
        &state.master_key,
        current.tenant.id,
        IBAN_CONTEXT,
        iban.as_bytes(),
    )
    .await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into payee_bank_account (person_id, iban_enc, iban_last4, holder_name, entered_by_account_id)
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(person)
    .bind(enc)
    .bind(&iban[iban.len() - 4..])
    .bind(p.holder_name.trim())
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Il tesoriere verifica l'IBAN (con chi l'ha comunicato, fuori dal gestionale): da qui vale per
/// i bonifici. Chi l'ha inserito non lo verifica. Permesso `payout.manage`.
#[utoipa::path(post, path = "/payee-accounts/{id}/verify", tag = "staff", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`staff.invalid`: chi verifica non è chi ha inserito"),
              (status = 404, body = ErrorBody)))]
pub async fn verify(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYOUT_MANAGE).await?;
    let done = sqlx::query(
        "update payee_bank_account set verified_by_account_id = $2, verified_at = now()
         where id = $1 and valid_to is null and verified_at is null",
    )
    .bind(id)
    .bind(current.id)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_check_violation() => {
            invalid("chi verifica l'IBAN non è chi l'ha inserito")
        }
        _ => e.into(),
    })?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PayoutInput {
    pub legal_entity_id: Uuid,
    pub execution_date: NaiveDate,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PayoutLine {
    pub person_name: String,
    pub amount_cents: i64,
    /// Perché resta fuori: `no_iban` o `not_verified`.
    pub reason: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Payout {
    pub id: Uuid,
    pub included: Vec<PayoutLine>,
    pub excluded: Vec<PayoutLine>,
    pub total_cents: i64,
}

/// Prepara la distinta dei bonifici: i compensi non pagati dell'entità, per chi ha un IBAN
/// valido e verificato dal tesoriere; gli altri restano fuori con il motivo. Permesso
/// `payout.manage`.
#[utoipa::path(post, path = "/payout-batches", tag = "staff", request_body = PayoutInput, security(("session" = [])),
    responses((status = 201, body = Payout), (status = 400, body = ErrorBody)))]
pub async fn prepare(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(p): Json<PayoutInput>,
) -> Result<(StatusCode, Json<Payout>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYOUT_MANAGE).await?;
    let iban: Option<String> =
        sqlx::query_scalar("select sepa_iban from legal_entity where id = $1")
            .bind(p.legal_entity_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    if iban.is_none() {
        return Err(invalid("l'entità non ha l'IBAN da cui pagare"));
    }
    // le righe dei compensi da pagare si bloccano: una distinta alla volta
    let rows: Vec<(Uuid, String, i64, Option<Uuid>, bool)> = sqlx::query_as(
        "select c.id, p.first_name || ' ' || p.last_name, c.amount_cents, a.id, a.verified_at is not null
         from compensation c
         join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         left join payee_bank_account a on a.tenant_id = g.tenant_id and a.person_id = g.person_id and a.valid_to is null
         where u.legal_entity_id = $1 and c.payout_batch_id is null and c.amount_cents > 0
         order by p.last_name, p.first_name
         for update of c",
    )
    .bind(p.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into payout_batch (legal_entity_id, execution_date, created_by_account_id) values ($1, $2, $3) returning id",
    )
    .bind(p.legal_entity_id)
    .bind(p.execution_date)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    let (mut included, mut excluded) = (vec![], vec![]);
    for (compensation, name, amount, account, verified) in rows {
        match (account, verified) {
            (Some(account), true) => {
                sqlx::query("update compensation set payout_batch_id = $2, paid_to_account_id = $3 where id = $1")
                    .bind(compensation)
                    .bind(id)
                    .bind(account)
                    .execute(&mut *tx)
                    .await?;
                included.push(PayoutLine {
                    person_name: name,
                    amount_cents: amount,
                    reason: None,
                });
            }
            (account, _) => excluded.push(PayoutLine {
                person_name: name,
                amount_cents: amount,
                reason: Some(
                    if account.is_some() {
                        "not_verified"
                    } else {
                        "no_iban"
                    }
                    .into(),
                ),
            }),
        }
    }
    // i rimborsi spese approvati, con le stesse regole sull'IBAN
    let claims: Vec<(Uuid, String, i64, Option<Uuid>, bool)> = sqlx::query_as(
        "select c.id, p.first_name || ' ' || p.last_name || ' (rimborso)', c.amount_cents, a.id, a.verified_at is not null
         from expense_claim c
         join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         left join payee_bank_account a on a.tenant_id = c.tenant_id and a.person_id = c.person_id and a.valid_to is null
         where c.legal_entity_id = $1 and c.status = 'approved' and c.payout_batch_id is null
         order by p.last_name, p.first_name
         for update of c",
    )
    .bind(p.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    for (claim, name, amount, account, verified) in claims {
        match (account, verified) {
            (Some(account), true) => {
                sqlx::query("update expense_claim set payout_batch_id = $2, paid_to_account_id = $3 where id = $1")
                    .bind(claim)
                    .bind(id)
                    .bind(account)
                    .execute(&mut *tx)
                    .await?;
                included.push(PayoutLine {
                    person_name: name,
                    amount_cents: amount,
                    reason: None,
                });
            }
            (account, _) => excluded.push(PayoutLine {
                person_name: name,
                amount_cents: amount,
                reason: Some(
                    if account.is_some() {
                        "not_verified"
                    } else {
                        "no_iban"
                    }
                    .into(),
                ),
            }),
        }
    }
    if included.is_empty() {
        return Err(invalid("nessun compenso da pagare con un IBAN verificato"));
    }
    let total_cents = included.iter().map(|l| l.amount_cents).sum();
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(Payout {
            id,
            included,
            excluded,
            total_cents,
        }),
    ))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PayoutBatch {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub execution_date: NaiveDate,
    pub status: String,
    pub transfers: i64,
    pub total_cents: i64,
}

/// Le distinte dei bonifici. Permesso `payout.manage`.
#[utoipa::path(get, path = "/payout-batches", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<PayoutBatch>)))]
pub async fn batches(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<PayoutBatch>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYOUT_MANAGE).await?;
    let rows = sqlx::query_as(
        "select b.id, b.legal_entity_id, b.execution_date, b.status,
                (select count(*) from compensation c where c.payout_batch_id = b.id)
                  + (select count(*) from expense_claim c where c.payout_batch_id = b.id) as transfers,
                (select coalesce(sum(c.amount_cents), 0)::bigint from compensation c where c.payout_batch_id = b.id)
                  + (select coalesce(sum(c.amount_cents), 0)::bigint from expense_claim c where c.payout_batch_id = b.id) as total_cents
         from payout_batch b order by b.created_at desc",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

type Transfer = (Uuid, String, Vec<u8>, String, i64);

/// Il file pain.001.001.09 della distinta, da caricare nell'home banking dell'entità.
/// Permesso `payout.manage`.
#[utoipa::path(get, path = "/payout-batches/{id}/xml", tag = "staff", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "pain.001", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn xml(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    use crate::bank_files::{euros, xml_escape};
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYOUT_MANAGE).await?;
    let (name, debtor_iban, execution, created): (String, Option<String>, NaiveDate, DateTime<Utc>) = sqlx::query_as(
        "select e.name, e.sepa_iban, b.execution_date, b.created_at from payout_batch b
         join legal_entity e on e.tenant_id = b.tenant_id and e.id = b.legal_entity_id where b.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let rows: Vec<Transfer> = sqlx::query_as(
        "select c.id, a.holder_name, a.iban_enc,
                'Compenso ' || p.first_name || ' ' || p.last_name || ' dal ' || to_char(c.period_start, 'DD/MM/YYYY')
                  || ' al ' || to_char(c.period_end, 'DD/MM/YYYY'), c.amount_cents
         from compensation c join payee_bank_account a on a.tenant_id = c.tenant_id and a.id = c.paid_to_account_id
         join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         where c.payout_batch_id = $1
         union all
         select c.id, a.holder_name, a.iban_enc, 'Rimborso spese ' || p.first_name || ' ' || p.last_name || ': ' || c.description,
                c.amount_cents
         from expense_claim c join payee_bank_account a on a.tenant_id = c.tenant_id and a.id = c.paid_to_account_id
         join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where c.payout_batch_id = $1
         order by 4",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let mut transfers = String::new();
    let mut total = 0;
    for (line, holder, enc, text, amount) in &rows {
        let iban = String::from_utf8(
            crypto::decrypt(
                &mut tx,
                &state.master_key,
                current.tenant.id,
                IBAN_CONTEXT,
                enc,
            )
            .await?,
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        total += amount;
        transfers.push_str(&format!(
            "<CdtTrfTxInf><PmtId><EndToEndId>{}</EndToEndId></PmtId><Amt><InstdAmt Ccy=\"EUR\">{}</InstdAmt></Amt>\
<Cdtr><Nm>{}</Nm></Cdtr><CdtrAcct><Id><IBAN>{iban}</IBAN></Id></CdtrAcct>\
<RmtInf><Ustrd>{}</Ustrd></RmtInf></CdtTrfTxInf>",
            line.simple().to_string().to_uppercase(),
            euros(*amount),
            xml_escape(holder),
            xml_escape(&text.chars().take(140).collect::<String>()),
        ));
    }
    tx.commit().await?;
    let msg = id.simple().to_string().to_uppercase();
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.001.001.09\"><CstmrCdtTrfInitn>\
<GrpHdr><MsgId>{msg}</MsgId><CreDtTm>{}</CreDtTm><NbOfTxs>{}</NbOfTxs><CtrlSum>{}</CtrlSum><InitgPty><Nm>{}</Nm></InitgPty></GrpHdr>\
<PmtInf><PmtInfId>{msg}</PmtInfId><PmtMtd>TRF</PmtMtd><NbOfTxs>{}</NbOfTxs><CtrlSum>{}</CtrlSum>\
<PmtTpInf><SvcLvl><Cd>SEPA</Cd></SvcLvl></PmtTpInf><ReqdExctnDt><Dt>{execution}</Dt></ReqdExctnDt>\
<Dbtr><Nm>{}</Nm></Dbtr><DbtrAcct><Id><IBAN>{}</IBAN></Id></DbtrAcct><DbtrAgt><FinInstnId/></DbtrAgt><ChrgBr>SLEV</ChrgBr>\
{transfers}</PmtInf></CstmrCdtTrfInitn></Document>",
        created.format("%Y-%m-%dT%H:%M:%S"),
        rows.len(),
        euros(total),
        xml_escape(&name),
        rows.len(),
        euros(total),
        xml_escape(&name),
        debtor_iban.unwrap_or_default(),
    );
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/xml".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"bonifici-{execution}.xml\""),
            ),
        ],
        body,
    )
        .into_response())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffRole {
    pub code: String,
    pub label: String,
}

/// I ruoli dello staff (elenco `staff_roles`, creato alla prima occorrenza). Permesso
/// `person.read`.
#[utoipa::path(get, path = "/staff-roles", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<StaffRole>)))]
pub async fn roles(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<StaffRole>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let locale = &current.tenant.default_locale;
    ensure_roles(&mut tx, locale).await?;
    let rows = sqlx::query_as(
        "select i.code, coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') as label
         from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
         where l.code = 'staff_roles' and i.active order by i.sort, i.code",
    )
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}
