//! Pratiche (analisi §17.8): servizi a terzi, sponsor, patrocini, contributi pubblici, con una
//! controparte, un importo, gli stati del loro tipo e l'incasso. I contributi pubblici incassati
//! nell'anno compaiono nella pagina trasparenza pubblica dell'ente, insieme al responsabile della
//! tutela dei minori se l'ente ha scelto di mostrarlo. Soglie e obblighi di pubblicazione da far
//! rivedere a un commercialista [S]: qui si pubblica tutto ciò che è segnato da pubblicare.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PRACTICE_MANAGE;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::PracticeInvalid(why.into())
}

/// I tipi predefiniti, creati alla prima occorrenza: codice, nome, stati, contributo pubblico.
const DEFAULTS: &[(&str, &str, &str, &[&str], bool)] = &[
    (
        "service",
        "Servizio a terzi",
        "Service for third parties",
        &["requested", "confirmed", "done", "paid"],
        false,
    ),
    (
        "sponsorship",
        "Sponsorizzazione",
        "Sponsorship",
        &["proposed", "signed", "paid"],
        false,
    ),
    (
        "patronage",
        "Patrocinio",
        "Patronage",
        &["requested", "granted", "denied"],
        false,
    ),
    (
        "public_grant",
        "Contributo pubblico",
        "Public grant",
        &["applied", "granted", "paid", "reported"],
        true,
    ),
];

async fn ensure_types(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    for (code, it, en, states, grant) in DEFAULTS {
        sqlx::query(
            "insert into practice_type (code, name_i18n, states, public_grant) values ($1, $2, $3, $4)
             on conflict (tenant_id, code) do nothing",
        )
        .bind(code)
        .bind(json!({"it": it, "en": en}))
        .bind(states)
        .bind(grant)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PracticeType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub states: Vec<String>,
    pub public_grant: bool,
}

/// I tipi di pratica. Permesso `practice.manage`.
#[utoipa::path(get, path = "/practice-types", tag = "practices", security(("session" = [])),
    responses((status = 200, body = Vec<PracticeType>)))]
pub async fn types(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<PracticeType>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PRACTICE_MANAGE).await?;
    ensure_types(&mut tx).await?;
    let rows = sqlx::query_as(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, states, public_grant
         from practice_type order by public_grant, code",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Practice {
    pub id: Uuid,
    pub practice_type_id: Uuid,
    pub type_name: String,
    pub public_grant: bool,
    pub legal_entity_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub organization_name: Option<String>,
    pub title: String,
    pub state: String,
    pub amount_cents: Option<i64>,
    pub due_on: Option<NaiveDate>,
    pub received_on: Option<NaiveDate>,
    pub received_cents: Option<i64>,
    pub published: bool,
    pub note: Option<String>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct PracticeQuery {
    /// Solo le pratiche ancora aperte (senza incasso) o con scadenza o incasso nell'anno.
    pub year: Option<i32>,
}

/// Le pratiche. Permesso `practice.manage`.
#[utoipa::path(get, path = "/practices", tag = "practices", params(PracticeQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Practice>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<PracticeQuery>,
) -> Result<Json<Vec<Practice>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PRACTICE_MANAGE).await?;
    let rows = sqlx::query_as(
        "select p.id, p.practice_type_id, coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
                t.public_grant, p.legal_entity_id, p.organization_id, o.name as organization_name, p.title,
                p.state, p.amount_cents, p.due_on, p.received_on, p.received_cents, p.published, p.note
         from practice p
         join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
         left join organization o on o.tenant_id = p.tenant_id and o.id = p.organization_id
         where p.deleted_at is null
           and ($2::int is null or p.received_on is null
                or extract(year from p.received_on) = $2 or extract(year from p.due_on) = $2)
         order by p.received_on is not null, p.due_on nulls last, p.created_at desc",
    )
    .bind(&current.tenant.default_locale)
    .bind(q.year)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PracticeInput {
    pub practice_type_id: Uuid,
    pub legal_entity_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub title: String,
    /// Uno degli stati del tipo; senza, il primo.
    pub state: Option<String>,
    pub amount_cents: Option<i64>,
    pub due_on: Option<NaiveDate>,
    pub received_on: Option<NaiveDate>,
    pub received_cents: Option<i64>,
    #[serde(default = "yes")]
    pub published: bool,
    pub note: Option<String>,
}

fn yes() -> bool {
    true
}

/// Controlla la pratica e ne restituisce lo stato (il primo del tipo se manca).
async fn checked(conn: &mut PgConnection, p: &PracticeInput) -> Result<String, AppError> {
    if p.title.trim().is_empty() {
        return Err(invalid("oggetto"));
    }
    if p.received_on.is_some() != p.received_cents.is_some() {
        return Err(invalid("data e importo dell'incasso vanno insieme"));
    }
    if p.amount_cents.is_some_and(|a| a < 0) || p.received_cents.is_some_and(|a| a < 0) {
        return Err(invalid("importo"));
    }
    let states: Vec<String> = sqlx::query_scalar("select states from practice_type where id = $1")
        .bind(p.practice_type_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| invalid("tipo"))?;
    match &p.state {
        None => Ok(states[0].clone()),
        Some(s) if states.contains(s) => Ok(s.clone()),
        Some(s) => Err(invalid(format!("stato {s}"))),
    }
}

/// Una nuova pratica. Permesso `practice.manage`.
#[utoipa::path(post, path = "/practices", tag = "practices", request_body = PracticeInput,
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(p): Json<PracticeInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PRACTICE_MANAGE).await?;
    let st = checked(&mut tx, &p).await?;
    let id = sqlx::query_scalar(
        "insert into practice (practice_type_id, legal_entity_id, organization_id, title, state, amount_cents, due_on,
                               received_on, received_cents, published, note, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) returning id",
    )
    .bind(p.practice_type_id)
    .bind(p.legal_entity_id)
    .bind(p.organization_id)
    .bind(p.title.trim())
    .bind(st)
    .bind(p.amount_cents)
    .bind(p.due_on)
    .bind(p.received_on)
    .bind(p.received_cents)
    .bind(p.published)
    .bind(p.note.filter(|n| !n.trim().is_empty()))
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Modifica una pratica (stato, incasso, pubblicazione). Permesso `practice.manage`.
#[utoipa::path(put, path = "/practices/{id}", tag = "practices", params(("id" = Uuid, Path)),
    request_body = PracticeInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(p): Json<PracticeInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PRACTICE_MANAGE).await?;
    let st = checked(&mut tx, &p).await?;
    let done = sqlx::query(
        "update practice set practice_type_id = $2, legal_entity_id = $3, organization_id = $4, title = $5, state = $6,
                amount_cents = $7, due_on = $8, received_on = $9, received_cents = $10, published = $11, note = $12
         where id = $1 and deleted_at is null",
    )
    .bind(id)
    .bind(p.practice_type_id)
    .bind(p.legal_entity_id)
    .bind(p.organization_id)
    .bind(p.title.trim())
    .bind(st)
    .bind(p.amount_cents)
    .bind(p.due_on)
    .bind(p.received_on)
    .bind(p.received_cents)
    .bind(p.published)
    .bind(p.note.filter(|n| !n.trim().is_empty()))
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicGrant {
    pub grantor: String,
    pub title: String,
    pub received_on: NaiveDate,
    pub received_cents: i64,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicOfficer {
    pub name: String,
    pub contact_email: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicOffice {
    pub name: String,
    pub role: String,
    pub starts_on: NaiveDate,
    pub ended_on: Option<NaiveDate>,
    /// Compenso annuo; 0 = a titolo gratuito, assente = non indicato.
    pub compensation_cents: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicBody {
    pub name: String,
    /// Le cariche in essere nell'anno.
    #[sqlx(json)]
    pub offices: Vec<PublicOffice>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TransparencyEntity {
    pub name: String,
    pub tax_code: Option<String>,
    pub grants: Vec<PublicGrant>,
    pub safeguarding_officer: Option<PublicOfficer>,
    /// Gli organi che l'ente pubblica, con cariche e compensi.
    pub bodies: Vec<PublicBody>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Transparency {
    pub year: i32,
    pub entities: Vec<TransparencyEntity>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct TransparencyQuery {
    /// Predefinito l'anno scorso, quello da pubblicare entro giugno.
    pub year: Option<i32>,
}

/// Pagina trasparenza: i contributi pubblici incassati nell'anno, il responsabile della tutela e
/// gli organi pubblicati con le cariche dell'anno e i compensi.
/// Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/transparency", tag = "public", params(TransparencyQuery),
    responses((status = 200, body = Transparency)))]
pub async fn transparency(
    State(state): State<AppState>,
    tenant: crate::tenancy::Tenant,
    Query(q): Query<TransparencyQuery>,
) -> Result<Json<Transparency>, AppError> {
    use chrono::Datelike;
    let year = q
        .year
        .unwrap_or_else(|| crate::tenancy::today_offline().year() - 1);
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let entities: Vec<(Uuid, String, Option<String>)> =
        sqlx::query_as("select id, name, tax_code from legal_entity order by name")
            .fetch_all(&mut *tx)
            .await?;
    let mut out = Vec::with_capacity(entities.len());
    for (id, name, tax_code) in entities {
        let grants = sqlx::query_as(
            "select coalesce(o.name, '') as grantor, p.title, p.received_on, p.received_cents
             from practice p
             join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
             left join organization o on o.tenant_id = p.tenant_id and o.id = p.organization_id
             where p.legal_entity_id = $1 and t.public_grant and p.published and p.deleted_at is null
               and p.received_on is not null and extract(year from p.received_on) = $2
             order by p.received_on",
        )
        .bind(id)
        .bind(year)
        .fetch_all(&mut *tx)
        .await?;
        let safeguarding_officer = sqlx::query_as(
            "select p.first_name || ' ' || p.last_name as name, coalesce(o.contact_email, p.email) as contact_email
             from safeguarding_officer o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
             where o.legal_entity_id = $1 and o.valid_to is null and o.public",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let bodies = sqlx::query_as(
            "select coalesce(b.name_i18n ->> $3, b.name_i18n ->> 'it') as name,
                    coalesce((select jsonb_agg(jsonb_build_object(
                                 'name', p.first_name || ' ' || p.last_name,
                                 'role', coalesce((select coalesce(i.label_i18n ->> $3, i.label_i18n ->> 'it') from option_item i
                                                   join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                                                   where l.code = 'office_roles' and i.code = o.role), o.role),
                                 'starts_on', o.starts_on, 'ended_on', o.ended_on,
                                 'compensation_cents', o.compensation_cents) order by o.starts_on, p.last_name)
                              from office o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
                              where o.body_id = b.id and extract(year from o.starts_on) <= $2
                                and (o.ended_on is null or extract(year from o.ended_on) >= $2)), '[]') as offices
             from body b where b.legal_entity_id = $1 and b.published order by name",
        )
        .bind(id)
        .bind(year)
        .bind(&tenant.default_locale)
        .fetch_all(&mut *tx)
        .await?;
        out.push(TransparencyEntity {
            name,
            tax_code,
            grants,
            safeguarding_officer,
            bodies,
        });
    }
    tx.commit().await?;
    Ok(Json(Transparency {
        year,
        entities: out,
    }))
}
