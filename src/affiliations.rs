//! Tessere di affiliazione (FSN, EPS, reti nazionali come ANBIMA): per persona, ente di
//! affiliazione, unità e stagione, con numero, tipo, validità e assicurazione. L'esportazione dà il
//! file da caricare sul portale dell'ente di affiliazione.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use chrono::NaiveDate;
use laravel::auth::Authorizable as _;
use laravel::model::{create, row, update};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, AffiliationBodyPolicy, CardPolicy};
use crate::support::time::from_naive;
use crate::tabular::{Cell, FileFormat, Table};

const KINDS: [&str; 5] = ["fsn", "dsa", "eps", "national_network", "other"];

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct AffiliationBody {
    /// Assente in ingresso.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub code: String,
    pub name: String,
    /// `fsn`, `dsa`, `eps`, `national_network`, `other`.
    pub kind: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

/// Enti di affiliazione. Permesso `person.read`.
#[utoipa::path(get, path = "/affiliation-bodies", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<AffiliationBody>)))]
pub async fn bodies(current: CurrentAccount) -> Result<Json<Vec<AffiliationBody>>, AppError> {
    current
        .authorize(AffiliationBodyPolicy::view_any, ())
        .await?;
    let rows = models::AffiliationBody::query()
        .order_by(models::AffiliationBody::name)
        .get()
        .await?
        .into_iter()
        .map(|b| AffiliationBody {
            id: Some(b.id),
            code: b.code,
            name: b.name,
            kind: b.kind,
        })
        .collect();
    Ok(Json(rows))
}

fn check_body(b: &AffiliationBody) -> Result<String, AppError> {
    let code = b.code.trim().to_lowercase();
    let ok = !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    if b.name.trim().is_empty() || !KINDS.contains(&b.kind.as_str()) {
        return Err(AppError::NameRequired);
    }
    Ok(code)
}

/// Nuovo ente di affiliazione, o modifica di quello con lo stesso codice. Permesso `structure.manage`.
#[utoipa::path(put, path = "/affiliation-bodies", tag = "structure", request_body = AffiliationBody,
    security(("session" = [])),
    responses((status = 200, body = Saved), (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`")))]
pub async fn save_body(
    current: CurrentAccount,
    Json(b): Json<AffiliationBody>,
) -> Result<Json<Saved>, AppError> {
    let code = check_body(&b)?;
    current.authorize(AffiliationBodyPolicy::manage, ()).await?;
    models::AffiliationBody::upsert(
        [row!(models::AffiliationBody {
            code: &code,
            name: b.name.trim(),
            kind: &b.kind,
        })],
        (
            models::AffiliationBody::tenant_id,
            models::AffiliationBody::code,
        ),
        [models::AffiliationBody::name, models::AffiliationBody::kind],
    )
    .await?;
    let id = models::AffiliationBody::query()
        .filter(models::AffiliationBody::code.eq(&code))
        .value(models::AffiliationBody::id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(Saved { id }))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Card {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub affiliation_body_id: Uuid,
    pub body_name: String,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    pub card_number: Option<String>,
    pub card_type: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub insurance: Option<String>,
}

const CARD_SELECT: &str = "select c.id, c.person_id, p.first_name, p.last_name, c.affiliation_body_id, b.name as body_name,
        c.section_id, c.season_id, c.card_number, c.card_type, c.valid_from, c.valid_to, c.insurance
     from card c
     join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
     join affiliation_body b on b.tenant_id = c.tenant_id and b.id = c.affiliation_body_id";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct CardsQuery {
    pub affiliation_body_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    /// Solo quelle valide in questo giorno.
    pub valid_on: Option<NaiveDate>,
}

/// Tessere di affiliazione, filtrabili per ente, stagione e validità. Permesso `person.read`.
#[utoipa::path(get, path = "/cards", tag = "persons", params(CardsQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Card>)))]
pub async fn cards(
    current: CurrentAccount,
    Query(q): Query<CardsQuery>,
) -> Result<Json<Vec<Card>>, AppError> {
    current.authorize(CardPolicy::view_any, ()).await?;
    // SQL: join con persona ed ente, ordinate per i loro nomi
    let rows = crate::sql::query_built(&format!(
        "{CARD_SELECT} where ($1::uuid is null or c.affiliation_body_id = $1) and ($2::uuid is null or c.season_id = $2)
           and ($3::date is null or $3 between c.valid_from and c.valid_to)
         order by b.name, p.last_name, p.first_name, c.valid_from desc"
    ))
    .bind(q.affiliation_body_id)
    .bind(q.season_id)
    .bind(q.valid_on).all()
    .await?;
    Ok(Json(rows))
}

/// Tessere di una persona, dalla più recente. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/cards", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Card>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<Card>>, AppError> {
    current.authorize(CardPolicy::view_any, ()).await?;
    // SQL: come sopra
    let rows = crate::sql::query_built(&format!(
        "{CARD_SELECT} where c.person_id = $1 order by c.valid_from desc"
    ))
    .bind(person)
    .all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CardsInput {
    /// Una o più persone: la stessa tessera per tutte (tesseramento di inizio stagione).
    pub person_ids: Vec<Uuid>,
    pub affiliation_body_id: Uuid,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    /// Numero: solo con una persona sola.
    pub card_number: Option<String>,
    pub card_type: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub insurance: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CardsCreated {
    pub created: usize,
    /// Persone che avevano già una tessera dello stesso ente con validità sovrapposta: saltate.
    pub skipped: Vec<Uuid>,
}

/// Registra tessere di affiliazione, anche in blocco; chi ne ha già una sovrapposta dello stesso
/// ente viene saltato. Permesso `person.write`.
#[utoipa::path(post, path = "/cards", tag = "persons", request_body = CardsInput, security(("session" = [])),
    responses((status = 201, body = CardsCreated),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`")))]
pub async fn create(
    current: CurrentAccount,
    Json(c): Json<CardsInput>,
) -> Result<(StatusCode, Json<CardsCreated>), AppError> {
    let number = c
        .card_number
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if c.valid_to < c.valid_from || (number.is_some() && c.person_ids.len() != 1) {
        return Err(AppError::DatesInvalid);
    }
    current.authorize(CardPolicy::write, ()).await?;
    let (valid_from, valid_to) = (from_naive(c.valid_from), from_naive(c.valid_to));
    let mut out = CardsCreated {
        created: 0,
        skipped: vec![],
    };
    for person in &c.person_ids {
        let overlap = models::Card::query()
            .filter(models::Card::person_id.eq(person))
            .filter(models::Card::affiliation_body_id.eq(c.affiliation_body_id))
            .filter(models::Card::valid_from.le(valid_to) & models::Card::valid_to.ge(valid_from))
            .exists()
            .await?;
        if overlap {
            out.skipped.push(*person);
            continue;
        }
        create!(models::Card {
            person_id: person,
            affiliation_body_id: c.affiliation_body_id,
            section_id: c.section_id,
            season_id: c.season_id,
            card_number: number,
            card_type: c.card_type.as_deref().filter(|t| !t.is_empty()),
            valid_from,
            valid_to,
            insurance: c.insurance.as_deref().filter(|i| !i.is_empty()),
        })
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => e.into(),
        })?;
        out.created += 1;
    }
    Ok((StatusCode::CREATED, Json(out)))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CardNumber {
    pub card_number: Option<String>,
}

/// Assegna o corregge il numero di una tessera (di solito arriva dal portale dopo il caricamento).
/// Permesso `person.write`.
#[utoipa::path(put, path = "/cards/{card}/number", tag = "persons", params(("card" = Uuid, Path)),
    request_body = CardNumber, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_number(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(n): Json<CardNumber>,
) -> Result<StatusCode, AppError> {
    current.authorize(CardPolicy::write, ()).await?;
    let card_number = n
        .card_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let done =
        update!(models::Card::query().filter(models::Card::id.eq(id)) { card_number }).await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ExportQuery {
    pub affiliation_body_id: Uuid,
    pub season_id: Option<Uuid>,
    /// `csv` (predefinito), `xlsx` o `pdf`.
    #[param(inline)]
    pub format: Option<FileFormat>,
}

/// La tabella delle tessere per l'ente di affiliazione, senza permessi né transazione.
pub(crate) async fn cards_table(
    _locale: &str,
    affiliation_body_id: Uuid,
    season_id: Option<Uuid>,
) -> Result<Table, AppError> {
    let body = models::AffiliationBody::find(affiliation_body_id)
        .await?
        .ok_or(AppError::NotFound)?
        .code;
    type Row = (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<NaiveDate>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        NaiveDate,
        NaiveDate,
    );
    // SQL: anagrafica dalla join con la persona, ordinate per cognome e nome
    let rows: Vec<Row> = crate::sql::query(
        "select p.last_name, p.first_name, p.tax_code, p.sex, p.birth_date, p.birth_place, p.citizenship, p.street,
                p.postal_code, p.city, p.province, p.email, c.card_number, c.card_type, c.valid_from, c.valid_to
         from card c join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where c.affiliation_body_id = $1 and ($2::uuid is null or c.season_id = $2) and p.deleted_at is null
         order by p.last_name, p.first_name",
    )
    .bind(affiliation_body_id)
    .bind(season_id).all()
    .await?;
    let text = |v: Option<String>| v.map_or(Cell::Empty, Cell::Text);
    Ok(Table {
        name: format!("tessere-{body}-{}", crate::tenancy::today_offline()),
        headers: [
            "Cognome",
            "Nome",
            "Codice fiscale",
            "Sesso",
            "Data di nascita",
            "Luogo di nascita",
            "Cittadinanza",
            "Indirizzo",
            "CAP",
            "Comune",
            "Provincia",
            "Email",
            "Numero tessera",
            "Tipo tessera",
            "Dal",
            "Al",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(|r| {
                vec![
                    Cell::Text(r.0),
                    Cell::Text(r.1),
                    text(r.2),
                    text(r.3),
                    r.4.map_or(Cell::Empty, Cell::Date),
                    text(r.5),
                    text(r.6),
                    text(r.7),
                    text(r.8),
                    text(r.9),
                    text(r.10),
                    text(r.11),
                    text(r.12),
                    text(r.13),
                    Cell::Date(r.14),
                    Cell::Date(r.15),
                ]
            })
            .collect(),
        archival: false,
    })
}

/// File per il portale dell'ente di affiliazione: anagrafica completa e dati della tessera, una
/// riga per tessera. Permesso `person.read`.
#[utoipa::path(get, path = "/cards/export", tag = "persons", params(ExportQuery), security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn export(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ExportQuery>,
) -> Result<Response, AppError> {
    current.authorize(CardPolicy::view_any, ()).await?;
    let table = cards_table(
        &current.tenant.default_locale,
        q.affiliation_body_id,
        q.season_id,
    )
    .await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            "Tessere",
        )
        .await
}
