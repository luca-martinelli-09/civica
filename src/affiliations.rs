//! Tessere di affiliazione (FSN, EPS, reti nazionali come ANBIMA): per persona, ente di
//! affiliazione, unità e stagione, con numero, tipo, validità e assicurazione. L'esportazione dà il
//! file da caricare sul portale dell'ente di affiliazione.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, PERSON_WRITE, STRUCTURE_MANAGE};
use crate::tabular::{Cell, FileFormat, Table};

const KINDS: [&str; 5] = ["fsn", "dsa", "eps", "national_network", "other"];

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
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
pub async fn bodies(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<AffiliationBody>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as("select id, code, name, kind from affiliation_body order by name")
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(b): Json<AffiliationBody>,
) -> Result<Json<Saved>, AppError> {
    let code = check_body(&b)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into affiliation_body (code, name, kind) values ($1, $2, $3)
         on conflict (tenant_id, code) do update set name = excluded.name, kind = excluded.kind returning id",
    )
    .bind(code)
    .bind(b.name.trim())
    .bind(&b.kind)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<CardsQuery>,
) -> Result<Json<Vec<Card>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{CARD_SELECT} where ($1::uuid is null or c.affiliation_body_id = $1) and ($2::uuid is null or c.season_id = $2)
           and ($3::date is null or $3 between c.valid_from and c.valid_to)
         order by b.name, p.last_name, p.first_name, c.valid_from desc"
    ))
    .bind(q.affiliation_body_id)
    .bind(q.season_id)
    .bind(q.valid_on)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Tessere di una persona, dalla più recente. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/cards", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Card>)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<Card>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{CARD_SELECT} where c.person_id = $1 order by c.valid_from desc"
    ))
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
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
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let mut out = CardsCreated {
        created: 0,
        skipped: vec![],
    };
    for person in &c.person_ids {
        let overlap: bool = sqlx::query_scalar(
            "select exists (select 1 from card where person_id = $1 and affiliation_body_id = $2
                              and valid_from <= $4 and valid_to >= $3)",
        )
        .bind(person)
        .bind(c.affiliation_body_id)
        .bind(c.valid_from)
        .bind(c.valid_to)
        .fetch_one(&mut *tx)
        .await?;
        if overlap {
            out.skipped.push(*person);
            continue;
        }
        sqlx::query(
            "insert into card (person_id, affiliation_body_id, section_id, season_id, card_number, card_type,
                               valid_from, valid_to, insurance)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(person)
        .bind(c.affiliation_body_id)
        .bind(c.section_id)
        .bind(c.season_id)
        .bind(number)
        .bind(c.card_type.as_deref().filter(|t| !t.is_empty()))
        .bind(c.valid_from)
        .bind(c.valid_to)
        .bind(c.insurance.as_deref().filter(|i| !i.is_empty()))
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => e.into(),
        })?;
        out.created += 1;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CardNumber {
    pub card_number: Option<String>,
}

/// Assegna o corregge il numero di una tessera (di solito arriva dal portale dopo il caricamento).
/// Permesso `person.write`.
#[utoipa::path(put, path = "/cards/{id}/number", tag = "persons", params(("id" = Uuid, Path)),
    request_body = CardNumber, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_number(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(n): Json<CardNumber>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let done = sqlx::query("update card set card_number = $2 where id = $1")
        .bind(id)
        .bind(
            n.card_number
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        )
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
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
    conn: &mut PgConnection,
    _locale: &str,
    affiliation_body_id: Uuid,
    season_id: Option<Uuid>,
) -> Result<Table, AppError> {
    let body: String = sqlx::query_scalar("select code from affiliation_body where id = $1")
        .bind(affiliation_body_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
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
    let rows: Vec<Row> = sqlx::query_as(
        "select p.last_name, p.first_name, p.tax_code, p.sex, p.birth_date, p.birth_place, p.citizenship, p.street,
                p.postal_code, p.city, p.province, p.email, c.card_number, c.card_type, c.valid_from, c.valid_to
         from card c join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where c.affiliation_body_id = $1 and ($2::uuid is null or c.season_id = $2) and p.deleted_at is null
         order by p.last_name, p.first_name",
    )
    .bind(affiliation_body_id)
    .bind(season_id)
    .fetch_all(&mut *conn)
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
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let table = cards_table(
        &mut tx,
        &current.tenant.default_locale,
        q.affiliation_body_id,
        q.season_id,
    )
    .await?;
    tx.commit().await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            "Tessere",
        )
        .await
}
