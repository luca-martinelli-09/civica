//! Pratiche (analisi §17.8): servizi a terzi, sponsor, patrocini, contributi pubblici, con una
//! controparte, un importo, gli stati del loro tipo e l'incasso. I contributi pubblici incassati
//! nell'anno compaiono nella pagina trasparenza pubblica dell'ente, insieme al responsabile della
//! tutela dei minori se l'ente ha scelto di mostrarlo. Soglie e obblighi di pubblicazione da far
//! rivedere a un commercialista [S]: qui si pubblica tutto ciò che è segnato da pubblicare.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::model::{create, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, LegalEntity, PracticePolicy};
use crate::support::time::from_naive;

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

async fn ensure_types() -> laravel::Result<()> {
    for (code, it, en, states, grant) in DEFAULTS {
        // SQL: gli stati sono un `text[]`, che il query builder non lega
        crate::sql::query(
            "insert into practice_type (code, name_i18n, states, public_grant) values ($1, $2, $3, $4)
             on conflict (tenant_id, code) do nothing",
        )
        .bind(code)
        .bind(json!({"it": it, "en": en}))
        .bind(states)
        .bind(grant).exec()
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
pub async fn types(current: CurrentAccount) -> Result<Json<Vec<PracticeType>>, AppError> {
    current.authorize(PracticePolicy::manage, ()).await?;
    ensure_types().await?;
    // SQL: gli stati sono un `text[]`
    let rows = crate::sql::query(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, states, public_grant
         from practice_type order by public_grant, code",
    )
    .bind(&current.tenant.default_locale).all()
    .await?;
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
    current: CurrentAccount,
    Query(q): Query<PracticeQuery>,
) -> Result<Json<Vec<Practice>>, AppError> {
    current.authorize(PracticePolicy::manage, ()).await?;
    // SQL: nomi da tipo e organizzazione, ordine con `nulls last`, contratto in chrono
    let rows = crate::sql::query(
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
    .bind(q.year).all()
    .await?;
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
async fn checked(p: &PracticeInput) -> Result<String, AppError> {
    if p.title.trim().is_empty() {
        return Err(invalid("oggetto"));
    }
    if p.received_on.is_some() != p.received_cents.is_some() {
        return Err(invalid("data e importo dell'incasso vanno insieme"));
    }
    if p.amount_cents.is_some_and(|a| a < 0) || p.received_cents.is_some_and(|a| a < 0) {
        return Err(invalid("importo"));
    }
    // SQL: gli stati sono un `text[]`
    let states: Vec<String> = crate::sql::query("select states from practice_type where id = $1")
        .bind(p.practice_type_id)
        .scalar_optional()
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
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn create(
    current: CurrentAccount,
    Json(p): Json<PracticeInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(PracticePolicy::manage, ()).await?;
    let st = checked(&p).await?;
    let id = create!(models::Practice {
        practice_type_id: p.practice_type_id,
        legal_entity_id: p.legal_entity_id,
        organization_id: p.organization_id,
        title: p.title.trim(),
        state: st,
        amount_cents: p.amount_cents,
        due_on: p.due_on.map(from_naive),
        received_on: p.received_on.map(from_naive),
        received_cents: p.received_cents,
        published: p.published,
        note: p.note.filter(|n| !n.trim().is_empty()),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Modifica una pratica (stato, incasso, pubblicazione). Permesso `practice.manage`.
#[utoipa::path(put, path = "/practices/{practice}", tag = "practices", params(("practice" = Uuid, Path)),
    request_body = PracticeInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(p): Json<PracticeInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(PracticePolicy::manage, ()).await?;
    let st = checked(&p).await?;
    use models::Practice;
    let done = update!(Practice::query().filter(Practice::id.eq(id) & Practice::is_kept()) {
        practice_type_id: p.practice_type_id,
        legal_entity_id: p.legal_entity_id,
        organization_id: p.organization_id,
        title: p.title.trim(),
        state: st,
        amount_cents: p.amount_cents,
        due_on: p.due_on.map(from_naive),
        received_on: p.received_on.map(from_naive),
        received_cents: p.received_cents,
        published: p.published,
        note: p.note.filter(|n| !n.trim().is_empty()),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicGrant {
    pub grantor: String,
    pub title: String,
    pub received_on: NaiveDate,
    pub received_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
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
    tenant: crate::tenancy::Tenant,
    Query(q): Query<TransparencyQuery>,
) -> Result<Json<Transparency>, AppError> {
    use chrono::Datelike;
    let year = q
        .year
        .unwrap_or_else(|| crate::tenancy::today_offline().year() - 1);
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .get()
        .await?;
    let mut out = Vec::with_capacity(entities.len());
    for entity in entities {
        let id = entity.id;
        // SQL: contributi con il nome dell'ente che li dà, contratto in chrono
        let grants = crate::sql::query(
            "select coalesce(o.name, '') as grantor, p.title, p.received_on, p.received_cents
             from practice p
             join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
             left join organization o on o.tenant_id = p.tenant_id and o.id = p.organization_id
             where p.legal_entity_id = $1 and t.public_grant and p.published and p.deleted_at is null
               and p.received_on is not null and extract(year from p.received_on) = $2
             order by p.received_on",
        )
        .bind(id)
        .bind(year).all()
        .await?;
        let safeguarding_officer = crate::safeguarding::officer_of(id)
            .await?
            .filter(|o| o.public)
            .map(|o| PublicOfficer {
                contact_email: o.contact(),
                name: format!("{} {}", o.person.first_name, o.person.last_name),
            });
        // SQL: le cariche dell'anno in `jsonb_agg`, con l'etichetta dall'elenco
        let bodies = crate::sql::query(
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
        .bind(&tenant.default_locale).all()
        .await?;
        out.push(TransparencyEntity {
            name: entity.name,
            tax_code: Some(entity.tax_code),
            grants,
            safeguarding_officer,
            bodies,
        });
    }
    Ok(Json(Transparency {
        year,
        entities: out,
    }))
}
