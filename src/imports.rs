//! Import guidato da Excel (piano F13): soci, rate aperte e beni in consegna da un file CSV o XLSX.
//! Il file si carica una volta; le sue colonne si abbinano ai campi (con un suggerimento dalle
//! intestazioni e gli abbinamenti salvati per nome); la prova a vuoto fa tutto in una transazione
//! che poi annulla, quindi il report di quadratura è quello dell'import vero: righe e totali del
//! file, righe con errore, righe e totali letti dal database. Le persone si riconoscono dal codice
//! fiscale (o da nome, cognome e data di nascita) e nascono se mancano. Ogni riga creata resta in
//! `import_row` con il riferimento esterno del file, così l'import si annulla entro `UNDO_DAYS`
//! giorni finché quelle righe non sono servite ad altro (un pagamento sulla rata, una ricevuta).

use std::collections::HashMap;

use crate::State;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::DATA_IMPORT;
use crate::person_io::{self, text};
use crate::tabular::{Cell, parse_date, read};

/// Giorni entro cui un import si annulla.
pub const UNDO_DAYS: i64 = 30;

/// Campi della persona, comuni a tutti i tipi (nome e cognome obbligatori).
const PERSON_FIELDS: &[&str] = &[
    "first_name",
    "last_name",
    "tax_code",
    "birth_date",
    "sex",
    "birth_place",
    "citizenship",
    "email",
    "phone",
    "street",
    "postal_code",
    "city",
    "province",
    "country",
];

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportKind {
    Members,
    Installments,
    Loans,
}

impl ImportKind {
    fn code(self) -> &'static str {
        match self {
            Self::Members => "members",
            Self::Installments => "installments",
            Self::Loans => "loans",
        }
    }

    fn parse(code: &str) -> Option<Self> {
        [Self::Members, Self::Installments, Self::Loans]
            .into_iter()
            .find(|k| k.code() == code)
    }

    /// Campi propri del tipo; i primi `required` sono obbligatori.
    fn fields(self) -> (&'static [&'static str], usize) {
        match self {
            Self::Members => (
                &[
                    "membership_type",
                    "admitted_on",
                    "category",
                    "member_number",
                    "period_start",
                    "period_end",
                    "external_ref",
                ],
                2,
            ),
            Self::Installments => (
                &[
                    "description",
                    "amount",
                    "due_date",
                    "section",
                    "nature",
                    "external_ref",
                ],
                3,
            ),
            Self::Loans => (
                &[
                    "asset",
                    "starts_on",
                    "due_on",
                    "kind",
                    "deposit",
                    "external_ref",
                ],
                1,
            ),
        }
    }

    fn all_fields(self) -> impl Iterator<Item = (&'static str, bool)> {
        let (own, required) = self.fields();
        PERSON_FIELDS
            .iter()
            .enumerate()
            .map(|(i, f)| (*f, i < 2))
            .chain(own.iter().enumerate().map(move |(i, f)| (*f, i < required)))
    }
}

/// Campo suggerito per un'intestazione del file.
fn guess(kind: ImportKind, header: &str) -> Option<&'static str> {
    let own = match person_io::header_key(header).as_str() {
        "id" | "codice" | "riferimento" | "rif" | "id esterno" | "codice esterno"
        | "external ref" => "external_ref",
        "tipo tessera" | "tessera" | "tipo socio" | "membership type" => "membership_type",
        "data ammissione" | "ammissione" | "ammesso il" | "socio dal" | "data iscrizione"
        | "admitted on" => "admitted_on",
        "categoria" | "category" => "category",
        "numero socio" | "n socio" | "numero tessera" | "matricola" | "member number" => {
            "member_number"
        }
        "quota dal" | "inizio periodo" | "valida dal" | "period start" => "period_start",
        "quota al" | "fine periodo" | "valida al" | "scadenza tessera" | "period end" => {
            "period_end"
        }
        "descrizione" | "causale" | "voce" | "description" => "description",
        "importo" | "euro" | "importo euro" | "amount" => "amount",
        "scadenza" | "data scadenza" | "scade il" | "due date" => "due_date",
        "sezione" | "settore" | "section" => "section",
        "natura" | "nature" => "nature",
        "bene" | "codice bene" | "strumento" | "inventario" | "asset" => "asset",
        "data consegna" | "consegnato il" | "consegna" | "starts on" => "starts_on",
        "restituzione" | "rientro" | "da restituire entro" | "due on" => "due_on",
        "tipo consegna" | "kind" => "kind",
        "cauzione" | "deposit" => "deposit",
        _ => return person_io::field_for(header),
    };
    kind.all_fields().any(|(f, _)| f == own).then_some(own)
}

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ImportInvalid(why.into())
}

/// Intestazioni e righe dati del file, senza le righe vuote.
/// Righe dati con il loro numero di riga nel file.
type Lines = Vec<(usize, Vec<Cell>)>;

fn table(bytes: &[u8]) -> Result<(Vec<String>, Lines), AppError> {
    let rows = read(bytes)?;
    let Some((headers, data)) = rows.split_first() else {
        return Err(AppError::ImportUnreadable);
    };
    let headers = headers
        .iter()
        .map(|h| text(h).unwrap_or_default().trim().to_owned())
        .collect();
    let data = data
        .iter()
        .enumerate()
        .filter(|(_, r)| r.iter().any(|c| *c != Cell::Empty))
        .map(|(i, r)| (i + 2, r.clone()))
        .collect();
    Ok((headers, data))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UploadQuery {
    pub kind: ImportKind,
    pub file_name: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportField {
    pub code: String,
    pub required: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportUpload {
    pub id: Uuid,
    pub kind: ImportKind,
    pub headers: Vec<String>,
    /// Le prime righe del file, come testo.
    pub sample: Vec<Vec<String>>,
    pub rows: usize,
    /// Abbinamento suggerito: intestazione → campo.
    pub mapping: HashMap<String, String>,
    pub fields: Vec<ImportField>,
}

/// Carica il file da importare (CSV o XLSX, prima riga: intestazioni) e suggerisce l'abbinamento
/// delle colonne. Non importa nulla. Permesso `data.import`.
#[utoipa::path(post, path = "/imports", tag = "imports", params(UploadQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 201, body = ImportUpload), (status = 400, body = ErrorBody, description = "`import.unreadable`")))]
pub async fn upload(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> Result<(StatusCode, Json<ImportUpload>), AppError> {
    // il permesso prima di leggere il file: leggerlo costa
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DATA_IMPORT).await?;
    let (headers, data) = table(&body)?;
    let id: Uuid = sqlx::query_scalar(
        "insert into import_run (kind, file_name, data, created_by_account_id) values ($1, $2, $3, $4) returning id",
    )
    .bind(q.kind.code())
    .bind(q.file_name.trim())
    .bind(body.as_ref())
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut mapping = HashMap::new();
    for h in &headers {
        if let Some(f) = guess(q.kind, h)
            && !mapping.values().any(|v| v == f)
        {
            mapping.insert(h.clone(), f.to_owned());
        }
    }
    Ok((
        StatusCode::CREATED,
        Json(ImportUpload {
            id,
            kind: q.kind,
            sample: data
                .iter()
                .take(3)
                .map(|(_, r)| r.iter().map(|c| text(c).unwrap_or_default()).collect())
                .collect(),
            rows: data.len(),
            headers,
            mapping,
            fields: q
                .kind
                .all_fields()
                .map(|(code, required)| ImportField {
                    code: code.to_owned(),
                    required,
                })
                .collect(),
        }),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ImportRunInput {
    /// Intestazione del file → campo.
    pub mapping: HashMap<String, String>,
    /// `true`: prova a vuoto, non resta nulla.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct ImportRowError {
    pub line: usize,
    /// Il riferimento della riga quando non viene da un file (`contatto 12`, `tessera 7`).
    #[serde(default)]
    pub reference: Option<String>,
    /// Codice di errore come quelli dell'API.
    pub code: String,
    pub detail: Option<String>,
}

/// Report di quadratura: le righe e i totali del file tornano con quelli importati più quelli
/// delle righe scartate.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct GuidedImportReport {
    pub dry_run: bool,
    /// Righe dati non vuote del file.
    pub rows: usize,
    /// Righe importate (o che si importerebbero).
    pub imported: usize,
    pub errors: Vec<ImportRowError>,
    pub persons_created: usize,
    pub persons_matched: usize,
    /// Righe già portate da un import precedente: si saltano, niente doppioni.
    #[serde(default)]
    pub already_imported: usize,
    /// Somma della colonna degli importi (rate) o delle cauzioni (consegne) su tutto il file.
    pub file_amount_cents: i64,
    /// La stessa somma sulle righe scartate.
    pub rejected_amount_cents: i64,
    /// La somma letta dal database dopo l'import.
    pub imported_amount_cents: i64,
    /// Righe importate lette dal database.
    pub imported_in_db: usize,
    /// Righe e totali tornano: file = importato + scartato.
    pub balanced: bool,
}

/// Le celle della riga per campo.
struct Row<'a> {
    cells: HashMap<&'static str, &'a Cell>,
}

impl Row<'_> {
    fn text(&self, field: &str) -> Option<String> {
        self.cells
            .get(field)
            .and_then(|c| text(c))
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
    }

    fn date(&self, field: &str) -> Result<Option<NaiveDate>, AppError> {
        match self.cells.get(field) {
            None | Some(Cell::Empty) => Ok(None),
            Some(Cell::Date(d)) => Ok(Some(*d)),
            Some(Cell::Text(t)) => parse_date(t).map(Some).ok_or(AppError::DateUnreadable),
            Some(Cell::Money(_)) => Err(AppError::DateUnreadable),
        }
    }

    fn cents(&self, field: &str) -> Result<Option<i64>, AppError> {
        match self.cells.get(field) {
            None | Some(Cell::Empty) => Ok(None),
            Some(Cell::Money(c)) => Ok(Some(*c)),
            Some(c) => text(c)
                .and_then(|t| crate::bank::parse_amount(&t))
                .map(Some)
                .ok_or_else(|| invalid(format!("importo illeggibile in {field}"))),
        }
    }

    fn required(&self, field: &str) -> Result<String, AppError> {
        self.text(field)
            .ok_or_else(|| invalid(format!("{field} mancante")))
    }
}

/// Quel che serve a tutte le righe di un import.
struct Run {
    id: Uuid,
    kind: ImportKind,
    account: Uuid,
    locale: String,
    today: NaiveDate,
    /// Persone già viste nel file: chiave → id.
    persons: HashMap<String, Uuid>,
}

/// Esito di una riga riuscita: la chiave della persona, il suo id, se è nuova.
struct Done {
    person: (String, Uuid, bool),
}

async fn record(
    conn: &mut PgConnection,
    run: Uuid,
    line: usize,
    entity: &str,
    id: Uuid,
    external_ref: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query(
        "insert into import_row (run_id, line, entity, entity_id, external_ref) values ($1, $2, $3, $4, $5)",
    )
    .bind(run)
    .bind(line as i32)
    .bind(entity)
    .bind(id)
    .bind(external_ref)
    .execute(conn)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            invalid("riferimento esterno già importato")
        }
        _ => e.into(),
    })?;
    Ok(())
}

/// La persona della riga: già vista nel file, già nell'ente o nuova.
async fn person(
    conn: &mut PgConnection,
    run: &Run,
    fields: &[Option<&'static str>],
    cells: &[Cell],
    line: usize,
) -> Result<(String, Uuid, bool), AppError> {
    let (p, unverified) = person_io::checked(person_io::row_input(fields, cells)?, run.today)?;
    let code = p.tax_code.clone().or_else(|| unverified.clone());
    let key = code.clone().unwrap_or_else(|| {
        format!(
            "{}|{}|{:?}",
            p.first_name.to_lowercase(),
            p.last_name.to_lowercase(),
            p.birth_date
        )
    });
    if let Some(id) = run.persons.get(&key) {
        return Ok((key, *id, false));
    }
    let existing: Vec<Uuid> = match (&code, p.birth_date) {
        (Some(code), _) => {
            sqlx::query_scalar("select id from person where tax_code = $1 and deleted_at is null")
                .bind(code)
                .fetch_all(&mut *conn)
                .await?
        }
        (None, Some(born)) => sqlx::query_scalar(
            "select id from person where lower(first_name) = lower($1) and lower(last_name) = lower($2)
               and birth_date = $3 and deleted_at is null and merged_into_person_id is null limit 2",
        )
        .bind(&p.first_name)
        .bind(&p.last_name)
        .bind(crate::support::time::to_naive(born))
        .fetch_all(&mut *conn)
        .await?,
        (None, None) => vec![],
    };
    if let [id] = existing[..] {
        return Ok((key, id, false));
    }
    let id = person_io::insert_checked(conn, p, unverified.as_deref()).await?;
    record(conn, run.id, line, "person", id, None).await?;
    Ok((key, id, true))
}

async fn member(
    conn: &mut PgConnection,
    run: &Run,
    row: &Row<'_>,
    person: Uuid,
) -> Result<(&'static str, Uuid, i64), AppError> {
    let kind = row.required("membership_type")?;
    let (type_id, legal_entity, categories): (Uuid, Uuid, Vec<String>) = sqlx::query_as(
        "select id, legal_entity_id, categories from membership_type
         where code = lower($1) or lower(name_i18n ->> 'it') = lower($1) or lower(name_i18n ->> 'en') = lower($1)
         order by active desc limit 1",
    )
    .bind(&kind)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| invalid(format!("tipo di tessera sconosciuto: {kind}")))?;
    let category = row
        .text("category")
        .or_else(|| categories.first().cloned())
        .unwrap_or_else(|| "ordinario".to_owned());
    if !categories.is_empty() && !categories.contains(&category) {
        return Err(invalid(format!(
            "categoria fuori dal tipo di tessera: {category}"
        )));
    }
    let admitted = row
        .date("admitted_on")?
        .ok_or_else(|| invalid("admitted_on mancante"))?;
    let id = crate::members::insert_membership(
        conn,
        &crate::members::NewMembership {
            legal_entity_id: legal_entity,
            person_id: person,
            membership_type_id: type_id,
            category: &category,
            admitted_on: admitted,
            admission_ref: None,
            ratified_on: Some(admitted),
            application_id: None,
        },
    )
    .await?;
    if let Some(number) = row.text("member_number") {
        let number: i32 = number
            .parse()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid("numero socio illeggibile"))?;
        sqlx::query("update membership set member_number = $2 where id = $1")
            .bind(id)
            .bind(number)
            .execute(&mut *conn)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(db) if db.is_unique_violation() => {
                    invalid(format!("numero socio {number} già usato"))
                }
                _ => e.into(),
            })?;
    }
    match (row.date("period_start")?, row.date("period_end")?) {
        (None, None) => {}
        (Some(start), Some(end)) if end >= start => {
            sqlx::query(
                "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
                 values ($1, $2, $3, $4, 'import')",
            )
            .bind(id)
            .bind(type_id)
            .bind(start)
            .bind(end)
            .execute(&mut *conn)
            .await?;
            crate::membership::recompute(conn, Some(id), run.today, "import").await?;
        }
        _ => return Err(invalid("periodo della quota incompleto o rovesciato")),
    }
    Ok(("membership", id, 0))
}

async fn installment(
    conn: &mut PgConnection,
    run: &Run,
    row: &Row<'_>,
    person: Uuid,
) -> Result<(&'static str, Uuid, i64), AppError> {
    let description = row.required("description")?;
    let amount = row
        .cents("amount")?
        .filter(|a| *a > 0)
        .ok_or_else(|| invalid("importo mancante o non positivo"))?;
    let due = row
        .date("due_date")?
        .ok_or_else(|| invalid("due_date mancante"))?;
    let (legal_entity, section): (Uuid, Option<Uuid>) = match row.text("section") {
        Some(s) => sqlx::query_as(
            "select legal_entity_id, id from section
             where code = $1 or lower(name_i18n ->> 'it') = lower($1) or lower(name_i18n ->> 'en') = lower($1) limit 1",
        )
        .bind(&s)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| invalid(format!("sezione sconosciuta: {s}")))?,
        None => {
            let entities: Vec<Uuid> = sqlx::query_scalar("select id from legal_entity limit 2")
                .fetch_all(&mut *conn)
                .await?;
            match entities[..] {
                [one] => (one, None),
                _ => return Err(invalid("con più entità serve la sezione")),
            }
        }
    };
    let nature = row
        .text("nature")
        .unwrap_or_else(|| "specific_consideration".to_owned());
    let charge: Uuid = sqlx::query_scalar(
        "insert into charge (legal_entity_id, section_id, person_id, source, description, fiscal_year,
                             list_amount_cents, revenue_nature_code, created_by_account_id)
         select $1, $2, $3, 'import', $4, $5, $6, code, $8 from platform.revenue_nature where code = $7
         returning id",
    )
    .bind(legal_entity)
    .bind(section)
    .bind(person)
    .bind(&description)
    .bind(due.year() as i16)
    .bind(amount)
    .bind(&nature)
    .bind(run.account)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| invalid(format!("natura sconosciuta: {nature}")))?;
    sqlx::query(
        "insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, $2, $3)",
    )
    .bind(charge)
    .bind(due)
    .bind(amount)
    .execute(&mut *conn)
    .await?;
    Ok(("charge", charge, amount))
}

async fn loan(
    conn: &mut PgConnection,
    run: &Run,
    row: &Row<'_>,
    person: Uuid,
) -> Result<(&'static str, Uuid, i64), AppError> {
    let code = row.required("asset")?.to_uppercase();
    let asset: Uuid = sqlx::query_scalar("select id from asset where code = $1")
        .bind(&code)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| invalid(format!("bene sconosciuto: {code}")))?;
    let kind = match row.text("kind") {
        Some(k) => k,
        None => sqlx::query_scalar(
            "select i.code from option_item i join option_list o on o.tenant_id = i.tenant_id and o.id = i.option_list_id
             where o.code = 'loan_kinds' and i.active order by i.sort limit 1",
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| invalid("nessun tipo di consegna"))?,
    };
    let deposit = row.cents("deposit")?.filter(|d| *d > 0);
    let id = crate::loans::insert(
        conn,
        &crate::loans::LoanInput {
            asset_id: Some(asset),
            asset_stock_id: None,
            quantity: 1,
            person_id: Some(person),
            organization_id: None,
            kind,
            enrollment_id: None,
            starts_on: row.date("starts_on")?,
            due_on: row.date("due_on")?,
            condition_out: None,
            accessories: vec![],
            deposit_cents: deposit,
            note: None,
        },
        run.account,
        &run.locale,
    )
    .await?;
    Ok(("asset_loan", id, deposit.unwrap_or(0)))
}

/// Una riga del file nella sua transazione annidata: o tutta o niente.
async fn import_line(
    conn: &mut PgConnection,
    run: &Run,
    fields: &[Option<&'static str>],
    cells: &[Cell],
    line: usize,
) -> Result<Done, AppError> {
    let row = Row {
        cells: fields
            .iter()
            .zip(cells)
            .filter_map(|(f, c)| f.map(|f| (f, c)))
            .collect(),
    };
    let mut sp = conn.begin().await?;
    let person = person(&mut sp, run, fields, cells, line).await?;
    let (entity, id, _amount) = match run.kind {
        ImportKind::Members => member(&mut sp, run, &row, person.1).await?,
        ImportKind::Installments => installment(&mut sp, run, &row, person.1).await?,
        ImportKind::Loans => loan(&mut sp, run, &row, person.1).await?,
    };
    record(
        &mut sp,
        run.id,
        line,
        entity,
        id,
        row.text("external_ref").as_deref(),
    )
    .await?;
    sp.commit().await?;
    Ok(Done { person })
}

/// Somma della colonna degli importi della riga, anche se la riga si scarta.
fn line_amount(kind: ImportKind, fields: &[Option<&'static str>], cells: &[Cell]) -> i64 {
    let field = match kind {
        ImportKind::Installments => "amount",
        ImportKind::Loans => "deposit",
        ImportKind::Members => return 0,
    };
    let row = Row {
        cells: fields
            .iter()
            .zip(cells)
            .filter_map(|(f, c)| f.map(|f| (f, c)))
            .collect(),
    };
    row.cents(field).ok().flatten().unwrap_or(0)
}

/// Prova a vuoto o import vero con l'abbinamento dato: il report di quadratura. La prova fa
/// le stesse scritture dell'import e poi le annulla. Permesso `data.import`.
#[utoipa::path(post, path = "/imports/{id}/run", tag = "imports", params(("id" = Uuid, Path)),
    request_body = ImportRunInput, security(("session" = [])),
    responses((status = 200, body = GuidedImportReport),
              (status = 400, body = ErrorBody, description = "`import.invalid` (abbinamento)"),
              (status = 409, body = ErrorBody, description = "`import.invalid`: già importato")))]
pub async fn run(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<ImportRunInput>,
) -> Result<Json<GuidedImportReport>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DATA_IMPORT).await?;
    let (kind, status, data): (String, String, Vec<u8>) =
        sqlx::query_as("select kind, status, data from import_run where id = $1 for update")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    if status != "ready" {
        return Err(invalid("file già importato"));
    }
    let kind = ImportKind::parse(&kind).ok_or(AppError::NotFound)?;
    let (headers, data) = table(&data)?;
    let known: Vec<(&'static str, bool)> = kind.all_fields().collect();
    let mut fields: Vec<Option<&'static str>> = Vec::with_capacity(headers.len());
    for h in &headers {
        let field = match input.mapping.get(h).filter(|f| !f.is_empty()) {
            Some(f) => Some(
                known
                    .iter()
                    .find(|(k, _)| k == f)
                    .map(|(k, _)| *k)
                    .ok_or_else(|| invalid(format!("campo sconosciuto: {f}")))?,
            ),
            None => None,
        };
        if field.is_some() && fields.contains(&field) {
            return Err(invalid(format!(
                "campo abbinato due volte: {}",
                field.unwrap_or_default()
            )));
        }
        fields.push(field);
    }
    let missing: Vec<&str> = known
        .iter()
        .filter(|(f, required)| *required && !fields.contains(&Some(*f)))
        .map(|(f, _)| *f)
        .collect();
    if !missing.is_empty() {
        return Err(invalid(format!(
            "campi obbligatori senza colonna: {}",
            missing.join(", ")
        )));
    }
    if kind == ImportKind::Loans {
        crate::inventory::ensure_lists(&mut tx, &current.tenant.default_locale).await?;
    }
    let mut run = Run {
        id,
        kind,
        account: current.id,
        locale: current.tenant.default_locale.clone(),
        today: crate::tenancy::today(&mut tx).await?,
        persons: HashMap::new(),
    };
    let mut report = GuidedImportReport {
        dry_run: input.dry_run,
        rows: data.len(),
        imported: 0,
        errors: vec![],
        persons_created: 0,
        persons_matched: 0,
        already_imported: 0,
        file_amount_cents: 0,
        rejected_amount_cents: 0,
        imported_amount_cents: 0,
        imported_in_db: 0,
        balanced: false,
    };
    let mut matched = std::collections::HashSet::new();
    for (line, cells) in &data {
        let amount = line_amount(kind, &fields, cells);
        report.file_amount_cents += amount;
        match import_line(&mut tx, &run, &fields, cells, *line).await {
            Ok(done) => {
                report.imported += 1;
                let (key, person, created) = done.person;
                if created {
                    report.persons_created += 1;
                } else if !run.persons.contains_key(&key) && matched.insert(person) {
                    report.persons_matched += 1;
                }
                run.persons.insert(key, person);
            }
            // un vincolo del database scarta la riga; il resto (connessione, bug) ferma tutto
            Err(e @ (AppError::Internal(_) | AppError::Db(_)))
                if !matches!(e, AppError::Db(sqlx::Error::Database(_))) =>
            {
                return Err(e);
            }
            Err(e) => {
                report.rejected_amount_cents += amount;
                report.errors.push(ImportRowError {
                    line: *line,
                    reference: None,
                    code: e.code().to_owned(),
                    detail: match &e {
                        AppError::Db(sqlx::Error::Database(db)) => Some(db.message().to_owned()),
                        _ => e.detail(),
                    },
                });
            }
        }
    }
    let (count, total): (i64, i64) = sqlx::query_as(
        "select count(*), coalesce(sum(case r.entity
                    when 'charge' then (select sum(i.amount_cents) from installment i where i.charge_id = r.entity_id)
                    when 'asset_loan' then (select sum(i.amount_cents) from asset_loan l
                                            join installment i on i.charge_id = l.deposit_charge_id where l.id = r.entity_id)
                    else 0 end), 0)::bigint
         from import_row r where r.run_id = $1 and r.entity <> 'person'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    report.imported_in_db = count as usize;
    report.imported_amount_cents = total;
    report.balanced = report.imported_in_db == report.imported
        && report.imported + report.errors.len() == report.rows
        && report.imported_amount_cents + report.rejected_amount_cents == report.file_amount_cents;
    let mapping =
        serde_json::to_value(&input.mapping).map_err(|e| AppError::Internal(e.to_string()))?;
    let saved = serde_json::to_value(&report).map_err(|e| AppError::Internal(e.to_string()))?;
    if input.dry_run {
        tx.rollback().await?;
        let mut tx = current.begin(&state.pool).await?;
        sqlx::query("update import_run set mapping = $2, report = $3 where id = $1")
            .bind(id)
            .bind(&mapping)
            .bind(&saved)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    } else {
        sqlx::query(
            "update import_run set mapping = $2, report = $3, status = 'done', imported_at = now() where id = $1",
        )
        .bind(id)
        .bind(&mapping)
        .bind(&saved)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }
    Ok(Json(report))
}

/// Annulla un import entro `UNDO_DAYS` giorni: cancella le righe create, dall'ultima. Se una è
/// servita ad altro (un pagamento sulla rata, un'iscrizione della persona) non tocca nulla.
/// Permesso `data.import`.
#[utoipa::path(post, path = "/imports/{id}/undo", tag = "imports", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`import.undo_blocked`")))]
pub async fn undo(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DATA_IMPORT).await?;
    let (status, imported_at): (String, Option<DateTime<Utc>>) =
        sqlx::query_as("select status, imported_at from import_run where id = $1 for update")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    if status != "done" {
        return Err(AppError::ImportUndoBlocked("l'import non è attivo".into()));
    }
    if imported_at.is_some_and(|t| t + chrono::Duration::days(UNDO_DAYS) < Utc::now()) {
        return Err(AppError::ImportUndoBlocked(format!(
            "passati {UNDO_DAYS} giorni"
        )));
    }
    let rows: Vec<(i32, String, Uuid)> = sqlx::query_as(
        "select line, entity, entity_id from import_row where run_id = $1 and created order by id desc",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for (line, entity, entity_id) in rows {
        remove(&mut tx, &entity, entity_id)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(db) if db.is_foreign_key_violation() => {
                    AppError::ImportUndoBlocked(format!(
                        "riga {line}: {entity} usata da {}",
                        db.table().unwrap_or("altri dati")
                    ))
                }
                _ => e.into(),
            })?;
    }
    sqlx::query("delete from import_row where run_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("update import_run set status = 'undone', undone_at = now() where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Cancella una riga creata dall'import con quel che le è nato attorno.
async fn remove(conn: &mut PgConnection, entity: &str, id: Uuid) -> Result<(), sqlx::Error> {
    match entity {
        "asset_loan" => {
            let (asset, deposit): (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
                "delete from asset_loan where id = $1 returning asset_id, deposit_charge_id",
            )
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
            if let Some(charge) = deposit {
                Box::pin(remove(conn, "charge", charge)).await?;
            }
            if let Some(asset) = asset {
                crate::loans::set_status(conn, asset, "available")
                    .await
                    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
            }
        }
        "charge" => {
            sqlx::query("delete from installment where charge_id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await?;
            sqlx::query("delete from charge where id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
        "membership" => {
            sqlx::query("delete from membership where id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
        _ => {
            sqlx::query("delete from person where id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ImportRunSummary {
    pub id: Uuid,
    pub kind: String,
    pub file_name: String,
    /// `ready`, `done`, `undone`.
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub imported_at: Option<DateTime<Utc>>,
    pub undone_at: Option<DateTime<Utc>>,
    /// Fino a quando si annulla.
    pub undo_until: Option<DateTime<Utc>>,
    #[schema(value_type = Option<GuidedImportReport>)]
    pub report: Option<Value>,
}

/// Gli import dell'ente, dai più recenti. Permesso `data.import`.
#[utoipa::path(get, path = "/imports", tag = "imports", security(("session" = [])),
    responses((status = 200, body = Vec<ImportRunSummary>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<ImportRunSummary>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DATA_IMPORT).await?;
    let rows = sqlx::query_as(
        "select id, kind, file_name, status, created_at, imported_at, undone_at,
                case when status = 'done' then imported_at + make_interval(days => $1) end as undo_until, report
         from import_run where status <> 'ready' or report is not null order by created_at desc limit 50",
    )
    .bind(UNDO_DAYS as i32)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ImportMapping {
    /// `members`, `installments`, `loans`.
    pub kind: String,
    pub name: String,
    #[schema(value_type = HashMap<String, String>)]
    pub mapping: sqlx::types::Json<HashMap<String, String>>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MappingQuery {
    pub kind: ImportKind,
}

/// Abbinamenti salvati per il tipo d'import. Permesso `data.import`.
#[utoipa::path(get, path = "/import-mappings", tag = "imports", params(MappingQuery), security(("session" = [])),
    responses((status = 200, body = Vec<ImportMapping>)))]
pub async fn mappings(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<MappingQuery>,
) -> Result<Json<Vec<ImportMapping>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DATA_IMPORT).await?;
    let rows = sqlx::query_as(
        "select kind, name, mapping from import_mapping where kind = $1 order by name",
    )
    .bind(q.kind.code())
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Salva (o sostituisce, con lo stesso nome) un abbinamento. Permesso `data.import`.
#[utoipa::path(put, path = "/import-mappings", tag = "imports", request_body = ImportMapping,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn save_mapping(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(m): Json<ImportMapping>,
) -> Result<StatusCode, AppError> {
    let kind = ImportKind::parse(&m.kind).ok_or_else(|| invalid("tipo d'import"))?;
    if m.name.trim().is_empty() {
        return Err(invalid("nome dell'abbinamento"));
    }
    if m.mapping
        .values()
        .any(|f| !f.is_empty() && !kind.all_fields().any(|(k, _)| k == f))
    {
        return Err(invalid("campo sconosciuto nell'abbinamento"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DATA_IMPORT).await?;
    sqlx::query(
        "insert into import_mapping (kind, name, mapping) values ($1, $2, $3)
         on conflict (tenant_id, kind, name) do update set mapping = excluded.mapping",
    )
    .bind(kind.code())
    .bind(m.name.trim())
    .bind(&m.mapping)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intestazioni_per_tipo() {
        assert_eq!(guess(ImportKind::Installments, "Importo €"), None);
        assert_eq!(guess(ImportKind::Installments, "Importo"), Some("amount"));
        assert_eq!(guess(ImportKind::Members, "Importo"), None);
        assert_eq!(
            guess(ImportKind::Members, "Numero socio"),
            Some("member_number")
        );
        assert_eq!(guess(ImportKind::Loans, "Codice fiscale"), Some("tax_code"));
        assert_eq!(guess(ImportKind::Loans, "Strumento"), Some("asset"));
    }
}
