//! Staff (analisi M11, schema §5.12): incarichi con inquadramento, ruolo dall'elenco
//! `staff_roles`, periodo e compenso; lettera d'incarico dal modello `lettera-incarico` con la
//! presa visione nel portale; compensi di un periodo calcolati dal registro (lezioni e minuti
//! svolti); IBAN del collaboratore cifrato, valido per i bonifici solo dopo la verifica del
//! tesoriere (che non è chi l'ha inserito); distinta SEPA dei bonifici (pain.001).

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use laravel::time::Timestamp;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::models::{
    self, Compensation as Paid, Engagement as Assigned, LegalEntity, OptionItem, PayeeBankAccount,
    PayoutBatch as Batch, StaffPolicy,
};
use crate::support::time::{from_naive, to_naive, to_utc};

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

async fn ensure_roles(locale: &str) -> Result<(), AppError> {
    // SQL: `on conflict do nothing returning id`: le voci solo a chi crea l'elenco
    let list: Option<Uuid> = crate::sql::query(
        "insert into option_list (code, name_i18n) values ('staff_roles', jsonb_build_object($1::text, 'Ruoli dello staff'))
         on conflict (tenant_id, code) do nothing returning id",
    )
    .bind(locale).scalar_optional()
    .await?;
    if let Some(list) = list {
        for (sort, (code, label)) in ROLES.iter().enumerate() {
            create!(OptionItem {
                option_list_id: list,
                code: *code,
                label_i18n: json!({ locale: label }),
                sort: sort as i32,
            })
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

// SQL (con `ENGAGEMENTS`): nomi da persona, sezione ed elenco dei ruoli, e il contratto in chrono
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
    current: CurrentAccount,
    Query(q): Query<EngagementQuery>,
) -> Result<Json<Vec<Engagement>>, AppError> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: `ENGAGEMENTS`, vedi sopra
    let rows = crate::sql::query_built(&format!(
        "{ENGAGEMENTS} where $2::uuid is null or g.person_id = $2
         order by g.valid_to is not null and g.valid_to < current_date, p.last_name, p.first_name"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.person_id)
    .all()
    .await?;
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

async fn check(locale: &str, e: &EngagementInput) -> Result<(), AppError> {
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
    ensure_roles(locale).await?;
    if !crate::inventory::in_list("staff_roles", &e.role).await? {
        return Err(invalid("ruolo fuori dall'elenco"));
    }
    Ok(())
}

/// Nuovo incarico. Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements", tag = "staff", request_body = EngagementInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody, description = "`staff.invalid`")))]
pub async fn create(
    current: CurrentAccount,
    Json(e): Json<EngagementInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(StaffPolicy::manage, ()).await?;
    check(&current.tenant.default_locale, &e).await?;
    let id = create!(Assigned {
        person_id: e.person_id,
        section_id: e.section_id,
        classification: &e.classification,
        role: &e.role,
        valid_from: from_naive(e.valid_from),
        valid_to: e.valid_to.map(from_naive),
        rate: e.rate.clone().filter(|r| !r.is_null()),
        note: e.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
    })
    .await?
    .id;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Modifica un incarico. Permesso `staff.manage`.
#[utoipa::path(put, path = "/engagements/{engagement}", tag = "staff", params(("engagement" = Uuid, Path)), request_body = EngagementInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(e): Json<EngagementInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(StaffPolicy::manage, ()).await?;
    check(&current.tenant.default_locale, &e).await?;
    let done = update!(Assigned::query().filter(Assigned::id.eq(id)) {
        person_id: e.person_id,
        section_id: e.section_id,
        classification: &e.classification,
        role: &e.role,
        valid_from: from_naive(e.valid_from),
        valid_to: e.valid_to.map(from_naive),
        rate: e.rate.clone().filter(|r| !r.is_null()),
        note: e.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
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
#[utoipa::path(post, path = "/engagements/{engagement}/letter", tag = "staff", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 404, body = ErrorBody)))]
pub async fn letter(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(StaffPolicy::manage, ()).await?;
    // SQL: `ENGAGEMENTS`, vedi sopra
    let e: Engagement = crate::sql::query_built(&format!("{ENGAGEMENTS} where g.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let extra = json!({"engagement": {
        "role": e.role_label, "classification": classification_label(&e.classification), "section": e.section_name,
        "valid_from": e.valid_from.to_string(), "valid_to": e.valid_to.map(|d| d.to_string()),
        "rate": e.rate.as_ref().and_then(rate_label),
    }});
    let doc = crate::actions::document_templates::issue_with(
        &current,
        "lettera-incarico",
        e.person_id,
        extra,
    )
    .await?;
    update!(Assigned::query().filter(Assigned::id.eq(id)) {
        letter_document_id: doc,
        letter_acknowledged_at: None::<Timestamp>,
    })
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: doc }),
    ))
}

/// Gli incarichi di chi accede, con la lettera da leggere. Basta l'accesso.
#[utoipa::path(get, path = "/portal/engagements", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Engagement>)))]
pub async fn portal(current: CurrentAccount) -> Result<Json<Vec<Engagement>>, AppError> {
    // SQL: `ENGAGEMENTS`, vedi sopra
    let rows = crate::sql::query_built(&format!(
        "{ENGAGEMENTS} where g.person_id = $2 and (g.valid_to is null or g.valid_to >= current_date) order by g.valid_from"
    ))
    .bind(&current.tenant.default_locale)
    .bind(current.person_id).all()
    .await?;
    Ok(Json(rows))
}

/// Presa visione della lettera d'incarico, dal portale di chi ha l'incarico. Basta l'accesso.
#[utoipa::path(post, path = "/portal/engagements/{engagement}/acknowledge", tag = "portal", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn acknowledge(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let done = update!(Assigned::query()
        .filter(Assigned::id.eq(id) & Assigned::person_id.eq(current.person_id))
        .filter(Assigned::letter_document_id.is_not_null() & Assigned::letter_acknowledged_at.is_null()) {
        letter_acknowledged_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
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
    engagement: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<CompensationPreview, AppError> {
    // SQL: lezioni e minuti svolti con `filter`, nel periodo in ora locale
    let (rate, lessons, minutes): (Option<Value>, i64, i64) = crate::sql::query(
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
    .bind(to).optional()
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
#[utoipa::path(get, path = "/engagements/{engagement}/compensation-preview", tag = "staff", params(("engagement" = Uuid, Path), Period),
    security(("session" = [])), responses((status = 200, body = CompensationPreview)))]
pub async fn preview(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(p): Query<Period>,
) -> Result<Json<CompensationPreview>, AppError> {
    current.authorize(StaffPolicy::manage, ()).await?;
    let out = preview_of(id, p.from, p.to).await?;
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
#[utoipa::path(post, path = "/engagements/{engagement}/compensations", tag = "staff", params(("engagement" = Uuid, Path)),
    request_body = CompensationInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn compensate(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<CompensationInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    if c.period_end < c.period_start || c.amount_cents.is_some_and(|a| a < 0) {
        return Err(invalid("periodo e importo"));
    }
    current.authorize(StaffPolicy::manage, ()).await?;
    let p = preview_of(id, c.period_start, c.period_end).await?;
    // ore o lezioni a due decimali (numeric(10,2))
    let units = p
        .units
        .map(|u| format!("{u:.2}").parse::<laravel::numeric::Decimal>())
        .transpose()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let saved = create!(Paid {
        engagement_id: id,
        period_start: from_naive(c.period_start),
        period_end: from_naive(c.period_end),
        units,
        amount_cents: c.amount_cents.unwrap_or(p.amount_cents),
        created_by_account_id: current.id,
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => invalid("compenso del periodo già registrato"),
        _ => e.into(),
    })?
    .id;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: saved }),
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
    current: CurrentAccount,
    Query(q): Query<CompensationQuery>,
) -> Result<Json<Vec<Compensation>>, AppError> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: nomi da incarico e persona, e il contratto in chrono
    let rows = crate::sql::query(
        "select c.id, c.engagement_id, g.person_id, p.first_name || ' ' || p.last_name as person_name,
                c.period_start, c.period_end, c.amount_cents, c.payout_batch_id
         from compensation c join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         where (not $1 or c.payout_batch_id is null) and ($2::uuid is null or g.person_id = $2)
         order by c.period_end desc, p.last_name",
    )
    .bind(q.unpaid)
    .bind(q.person_id).all()
    .await?;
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

/// Il conto valido del collaboratore (solo le ultime cifre). Lo staff o la persona stessa.
#[utoipa::path(get, path = "/persons/{person}/payee-account", tag = "staff", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Option<PayeeAccount>)))]
pub async fn payee_account(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Option<PayeeAccount>>, AppError> {
    current.authorize(StaffPolicy::edit_person, &person).await?;
    let row = PayeeBankAccount::query()
        .filter(PayeeBankAccount::person_id.eq(person) & PayeeBankAccount::valid_to.is_null())
        .first()
        .await?
        .map(|a| PayeeAccount {
            id: a.id,
            iban_last4: a.iban_last4,
            holder_name: a.holder_name,
            valid_from: to_naive(a.valid_from),
            verified_at: a.verified_at.map(to_utc),
            entered_by_me: a.entered_by_account_id == Some(current.id),
        });
    Ok(Json(row))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PayeeInput {
    pub iban: String,
    pub holder_name: String,
}

/// Nuovo IBAN del collaboratore: sostituisce il precedente e non vale per i bonifici finché il
/// tesoriere non lo verifica. Lo staff o la persona stessa.
#[utoipa::path(post, path = "/persons/{person}/payee-account", tag = "staff", params(("person" = Uuid, Path)),
    request_body = PayeeInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn set_payee_account(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(p): Json<PayeeInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    let iban = crate::bank_files::iban(&p.iban).ok_or_else(|| invalid("IBAN non valido"))?;
    if p.holder_name.trim().is_empty() {
        return Err(invalid("intestatario"));
    }
    current.authorize(StaffPolicy::edit_person, &person).await?;
    PayeeBankAccount::query()
        .filter(PayeeBankAccount::person_id.eq(person) & PayeeBankAccount::valid_to.is_null())
        .update_values(values! { valid_to: db::raw!("current_date") })
        .await?;
    let enc = crypto::encrypt(
        &state.master_key,
        current.tenant.id,
        IBAN_CONTEXT,
        iban.as_bytes(),
    )
    .await?;
    let id = create!(PayeeBankAccount {
        person_id: person,
        iban_enc: enc,
        iban_last4: &iban[iban.len() - 4..],
        holder_name: p.holder_name.trim(),
        entered_by_account_id: current.id,
    })
    .await?
    .id;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Il tesoriere verifica l'IBAN (con chi l'ha comunicato, fuori dal gestionale): da qui vale per
/// i bonifici. Chi l'ha inserito non lo verifica. Permesso `payout.manage`.
#[utoipa::path(post, path = "/payee-accounts/{payee_account}/verify", tag = "staff", params(("payee_account" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`staff.invalid`: chi verifica non è chi ha inserito"),
              (status = 404, body = ErrorBody)))]
pub async fn verify(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(StaffPolicy::pay, ()).await?;
    let done = update!(PayeeBankAccount::query()
        .filter(PayeeBankAccount::id.eq(id) & PayeeBankAccount::valid_to.is_null())
        .filter(PayeeBankAccount::verified_at.is_null()) {
        verified_by_account_id: current.id,
        verified_at: laravel::now(),
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => {
            invalid("chi verifica l'IBAN non è chi l'ha inserito")
        }
        _ => e.into(),
    })?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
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
    current: CurrentAccount,
    Json(p): Json<PayoutInput>,
) -> Result<(StatusCode, Json<Payout>), AppError> {
    current.authorize(StaffPolicy::pay, ()).await?;
    let iban = LegalEntity::query()
        .filter(LegalEntity::id.eq(p.legal_entity_id))
        .value(LegalEntity::sepa_iban)
        .await?
        .ok_or(AppError::NotFound)?;
    if iban.is_none() {
        return Err(invalid("l'entità non ha l'IBAN da cui pagare"));
    }
    // le righe dei compensi da pagare si bloccano: una distinta alla volta
    // SQL: `for update of c` con il conto valido in `left join`
    let rows: Vec<(Uuid, String, i64, Option<Uuid>, bool)> = crate::sql::query(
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
    .bind(p.legal_entity_id).all()
    .await?;
    let id = create!(Batch {
        legal_entity_id: p.legal_entity_id,
        execution_date: from_naive(p.execution_date),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    let (mut included, mut excluded) = (vec![], vec![]);
    for (compensation, name, amount, account, verified) in rows {
        match (account, verified) {
            (Some(account), true) => {
                update!(Paid::query().filter(Paid::id.eq(compensation)) {
                    payout_batch_id: id,
                    paid_to_account_id: account,
                })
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
    // SQL: `for update of c` con il conto valido in `left join`
    let claims: Vec<(Uuid, String, i64, Option<Uuid>, bool)> = crate::sql::query(
        "select c.id, p.first_name || ' ' || p.last_name || ' (rimborso)', c.amount_cents, a.id, a.verified_at is not null
         from expense_claim c
         join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         left join payee_bank_account a on a.tenant_id = c.tenant_id and a.person_id = c.person_id and a.valid_to is null
         where c.legal_entity_id = $1 and c.status = 'approved' and c.payout_batch_id is null
         order by p.last_name, p.first_name
         for update of c",
    )
    .bind(p.legal_entity_id).all()
    .await?;
    for (claim, name, amount, account, verified) in claims {
        match (account, verified) {
            (Some(account), true) => {
                update!(models::ExpenseClaim::query().filter(models::ExpenseClaim::id.eq(claim)) {
                    payout_batch_id: id,
                    paid_to_account_id: account,
                })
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
pub async fn batches(current: CurrentAccount) -> Result<Json<Vec<PayoutBatch>>, AppError> {
    current.authorize(StaffPolicy::pay, ()).await?;
    // SQL: conteggi e somme di due tabelle per distinta, e il contratto in chrono
    let rows = crate::sql::query(
        "select b.id, b.legal_entity_id, b.execution_date, b.status,
                (select count(*) from compensation c where c.payout_batch_id = b.id)
                  + (select count(*) from expense_claim c where c.payout_batch_id = b.id) as transfers,
                (select coalesce(sum(c.amount_cents), 0)::bigint from compensation c where c.payout_batch_id = b.id)
                  + (select coalesce(sum(c.amount_cents), 0)::bigint from expense_claim c where c.payout_batch_id = b.id) as total_cents
         from payout_batch b order by b.created_at desc",
    ).all()
    .await?;
    Ok(Json(rows))
}

type Transfer = (Uuid, String, Vec<u8>, String, i64);

/// Il file pain.001.001.09 della distinta, da caricare nell'home banking dell'entità.
/// Permesso `payout.manage`.
#[utoipa::path(get, path = "/payout-batches/{payout_batch}/xml", tag = "staff", params(("payout_batch" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "pain.001", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn xml(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    use crate::bank_files::{euros, xml_escape};
    current.authorize(StaffPolicy::pay, ()).await?;
    let batch = Batch::find(id).await?.ok_or(AppError::NotFound)?;
    let entity = LegalEntity::find_or_fail(batch.legal_entity_id).await?;
    let (name, debtor_iban) = (entity.name, entity.sepa_iban);
    let (execution, created) = (to_naive(batch.execution_date), to_utc(batch.created_at));
    // SQL: `union all` di compensi e rimborsi con le causali composte
    let rows: Vec<Transfer> = crate::sql::query(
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
    .bind(id).all()
    .await?;
    let mut transfers = String::new();
    let mut total = 0;
    for (line, holder, enc, text, amount) in &rows {
        let iban = String::from_utf8(
            crypto::decrypt(&state.master_key, current.tenant.id, IBAN_CONTEXT, enc).await?,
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

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct StaffRole {
    pub code: String,
    pub label: String,
}

/// I ruoli dello staff (elenco `staff_roles`, creato alla prima occorrenza). Permesso
/// `person.read`.
#[utoipa::path(get, path = "/staff-roles", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<StaffRole>)))]
pub async fn roles(current: CurrentAccount) -> Result<Json<Vec<StaffRole>>, AppError> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_roles(locale).await?;
    let rows = db::table("option_item as i")
        .join("option_list as l", col("l.id").eq(col("i.option_list_id")))
        .select(["i.code"])
        .add_select([
            db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')").alias("label"),
        ])
        .filter(col("l.code").eq("staff_roles") & col("i.active").eq(true))
        .order_by("i.sort")
        .order_by("i.code")
        .get()
        .await?;
    Ok(Json(rows))
}
