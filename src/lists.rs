//! Esportazioni in un posto solo: il catalogo degli elenchi da scaricare (persone, soci, prima
//! nota, detrazioni…), ognuno con i suoi filtri. Ogni elenco si costruisce come lo costruiva la
//! sua pagina, poi qui si cerca un testo in tutte le colonne, si ordina per una colonna e si
//! tengono le colonne scelte, nell'ordine scelto. Le colonne si riconoscono dall'intestazione.
//! I modelli salvati (`exports`) usano lo stesso catalogo.

use std::cmp::Ordering;

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::response::Response;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{LEDGER_MANAGE, PAYMENT_RECORD, PERSON_READ, has};
use crate::tabular::{Cell, FileFormat, Table};

/// I filtri di tutti gli elenchi: ognuno usa i suoi (`ListInfo.filters`).
#[derive(Deserialize, Serialize, Default, Clone, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct ListParams {
    pub legal_entity_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    pub space_id: Option<Uuid>,
    pub affiliation_body_id: Option<Uuid>,
    pub cash_account_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub cost_center_id: Option<Uuid>,
    /// Tipo di movimento della prima nota (`payment`, `expense`…).
    pub source: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub year: Option<i32>,
    pub relationship_type_id: Option<Uuid>,
    /// Rapporti: aggiunge gli incarichi dello staff classificati da volontario.
    pub volunteer_engagements: Option<bool>,
    /// Testo cercato in tutte le colonne.
    pub q: Option<String>,
    /// Intestazioni delle colonne da tenere, in ordine, separate da `|`; vuoto = tutte.
    pub columns: Option<String>,
    /// Intestazione della colonna per l'ordine; `-` davanti per l'ordine inverso.
    pub sort: Option<String>,
}

/// Un elenco del catalogo.
pub(crate) struct List {
    code: &'static str,
    label: &'static str,
    permission: &'static str,
    /// `legal_entity`, `section`, `season`, `event`, `space`, `affiliation_body`, `cash_account`,
    /// `tag`, `cost_center`, `source`, `period` (dal–al), `year`, `relationship_type`,
    /// `volunteer_engagements` (sì/no).
    filters: &'static [&'static str],
    required: &'static [&'static str],
}

const LISTS: &[List] = &[
    List {
        code: "people",
        label: "Persone",
        permission: PERSON_READ,
        filters: &[],
        required: &[],
    },
    List {
        code: "members",
        label: "Soci attivi",
        permission: PERSON_READ,
        filters: &["legal_entity"],
        required: &[],
    },
    List {
        code: "members_book",
        label: "Libro soci",
        permission: PERSON_READ,
        filters: &["legal_entity"],
        required: &["legal_entity"],
    },
    List {
        code: "enrolled",
        label: "Iscritti",
        permission: PERSON_READ,
        filters: &["section", "season"],
        required: &[],
    },
    List {
        code: "cards",
        label: "Tessere per ente di affiliazione",
        permission: PERSON_READ,
        filters: &["affiliation_body", "season"],
        required: &["affiliation_body"],
    },
    List {
        code: "movements",
        label: "Prima nota",
        permission: LEDGER_MANAGE,
        filters: &[
            "period",
            "legal_entity",
            "cash_account",
            "tag",
            "cost_center",
            "source",
        ],
        required: &[],
    },
    List {
        code: "deductions",
        label: "Detrazioni",
        permission: PERSON_READ,
        filters: &["year", "legal_entity"],
        required: &[],
    },
    List {
        code: "section_revenue",
        label: "Incassi per sezione",
        permission: PAYMENT_RECORD,
        filters: &["legal_entity", "period"],
        required: &["legal_entity", "period"],
    },
    List {
        code: "relationships",
        label: "Rapporti",
        permission: PERSON_READ,
        filters: &[
            "relationship_type",
            "section",
            "period",
            "volunteer_engagements",
        ],
        required: &[],
    },
    List {
        code: "bookings",
        label: "Prenotazioni",
        permission: PAYMENT_RECORD,
        filters: &["space", "period"],
        required: &["space", "period"],
    },
];

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ExportInvalid(why.into())
}

/// L'elenco del catalogo con quel codice.
pub(crate) fn info(code: &str) -> Result<&'static List, AppError> {
    LISTS
        .iter()
        .find(|l| l.code == code)
        .ok_or_else(|| invalid("elenco"))
}

/// L'elenco costruito con i suoi filtri, senza ricerca, ordine e scelta delle colonne. `current`
/// manca quando lo prepara il worker: allora le persone escono senza campi personalizzati.
pub(crate) async fn build(
    conn: &mut PgConnection,
    current: Option<&CurrentAccount>,
    locale: &str,
    code: &str,
    p: &ListParams,
) -> Result<Table, AppError> {
    let list = info(code)?;
    for r in list.required {
        let missing = match *r {
            "legal_entity" => p.legal_entity_id.is_none(),
            "affiliation_body" => p.affiliation_body_id.is_none(),
            "space" => p.space_id.is_none(),
            "period" => p.from.is_none() || p.to.is_none(),
            _ => false,
        };
        if missing {
            return Err(invalid(format!("filtro obbligatorio: {r}")));
        }
    }
    let last_year = crate::tenancy::today(&mut *conn).await?.year() - 1;
    match code {
        "people" => {
            crate::person_io::people_table(conn, current, locale, Some("*"), None, None).await
        }
        "members" | "enrolled" => scoped(conn, code, p).await,
        "members_book" => {
            crate::admissions::members_book_table(conn, locale, p.legal_entity_id.unwrap()).await
        }
        "cards" => {
            crate::affiliations::cards_table(
                conn,
                locale,
                p.affiliation_body_id.unwrap(),
                p.season_id,
            )
            .await
        }
        "movements" => {
            let q = crate::ledger::MovementQuery {
                from: p.from,
                to: p.to,
                legal_entity_id: p.legal_entity_id,
                cash_account_id: p.cash_account_id,
                tag_id: p.tag_id,
                cost_center_id: p.cost_center_id,
                source: p.source.clone(),
                ..Default::default()
            };
            crate::ledger::movements_table(conn, locale, &q).await
        }
        "deductions" => {
            crate::fiscal::tax_summary_table(
                conn,
                locale,
                p.year.unwrap_or(last_year),
                p.legal_entity_id,
            )
            .await
        }
        "section_revenue" => {
            crate::section_revenue::revenue_table(
                conn,
                locale,
                p.legal_entity_id.unwrap(),
                p.from.unwrap(),
                p.to.unwrap(),
            )
            .await
        }
        "relationships" => {
            let f = crate::relationships::RelationshipFilter {
                type_id: p.relationship_type_id,
                section_id: p.section_id,
                from: p.from,
                to: p.to,
                volunteer_engagements: p.volunteer_engagements.unwrap_or(false),
            };
            crate::relationships::relationships_table(conn, current, locale, &f).await
        }
        "bookings" => {
            // il periodo va dall'inizio del primo giorno alla fine dell'ultimo, ora italiana
            let rome = |day: NaiveDate| {
                day.and_time(chrono::NaiveTime::MIN)
                    .and_local_timezone(chrono_tz::Europe::Rome)
                    .earliest()
                    .map(|t| t.to_utc())
                    .ok_or_else(|| invalid("periodo"))
            };
            let to = p.to.unwrap().succ_opt().ok_or_else(|| invalid("periodo"))?;
            crate::bookings::bookings_table(
                conn,
                locale,
                p.space_id.unwrap(),
                rome(p.from.unwrap())?,
                rome(to)?,
            )
            .await
        }
        _ => Err(invalid("elenco")),
    }
}

/// Colonne di soci attivi e iscritti: codice, intestazione, data o testo.
type Column = (&'static str, &'static str, bool);

const MEMBER_COLUMNS: &[Column] = &[
    ("last_name", "Cognome", false),
    ("first_name", "Nome", false),
    ("tax_code", "Codice fiscale", false),
    ("birth_date", "Nascita", true),
    ("city", "Comune", false),
    ("email", "Email", false),
    ("member_number", "Numero socio", false),
    ("category", "Categoria", false),
    ("admitted_on", "Ammesso il", true),
    ("entity", "Ente", false),
];

const ENROLLED_COLUMNS: &[Column] = &[
    ("last_name", "Cognome", false),
    ("first_name", "Nome", false),
    ("tax_code", "Codice fiscale", false),
    ("birth_date", "Nascita", true),
    ("city", "Comune", false),
    ("email", "Email", false),
    ("offer", "Attività", false),
    ("section", "Sezione", false),
    ("season", "Stagione", false),
    ("status", "Stato", false),
    ("enrolled_on", "Iscritto il", true),
];

const PERSON: &str = "p.last_name, p.first_name, p.tax_code, p.birth_date, p.city, p.email";

/// Soci attivi (per ente) e iscritti con il posto (per sezione e stagione): attivi, in prova o
/// sospesi, quelli che l'assicurazione copre.
async fn scoped(conn: &mut PgConnection, code: &str, p: &ListParams) -> Result<Table, AppError> {
    let (columns, sql) = if code == "members" {
        (
            MEMBER_COLUMNS,
            format!(
                "select {PERSON}, m.member_number::text as member_number, m.category, m.admitted_on, e.name as entity
                 from membership m
                 join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
                 join legal_entity e on e.tenant_id = m.tenant_id and e.id = m.legal_entity_id
                 where m.ended_on is null and p.deleted_at is null
                   and ($1::uuid is null or m.legal_entity_id = $1) and $2::uuid is null
                 order by p.last_name, p.first_name"
            ),
        )
    } else {
        (
            ENROLLED_COLUMNS,
            format!(
                "select {PERSON}, coalesce(f.name_i18n ->> 'it', f.code) as offer,
                        coalesce(s.name_i18n ->> 'it', s.code) as section, se.code as season, en.status,
                        (en.created_at at time zone 'Europe/Rome')::date as enrolled_on
                 from enrollment en
                 join person p on p.tenant_id = en.tenant_id and p.id = en.person_id
                 join offer f on f.tenant_id = en.tenant_id and f.id = en.offer_id
                 join section s on s.tenant_id = f.tenant_id and s.id = f.section_id
                 left join season se on se.tenant_id = f.tenant_id and se.id = f.season_id
                 where en.status in ('active', 'trial', 'suspended') and p.deleted_at is null
                   and ($1::uuid is null or f.section_id = $1) and ($2::uuid is null or f.season_id = $2)
                 order by section, offer, p.last_name, p.first_name"
            ),
        )
    };
    let (first, second) = if code == "members" {
        (p.legal_entity_id, None)
    } else {
        (p.section_id, p.season_id)
    };
    let rows = sqlx::query(&sql)
        .bind(first)
        .bind(second)
        .fetch_all(conn)
        .await?;
    Ok(Table {
        name: if code == "members" {
            "soci".into()
        } else {
            "iscritti".into()
        },
        headers: columns.iter().map(|(_, h, _)| (*h).to_owned()).collect(),
        rows: rows
            .iter()
            .map(|r| {
                columns
                    .iter()
                    .map(|(k, _, date)| {
                        if *date {
                            r.try_get::<Option<NaiveDate>, _>(*k)
                                .ok()
                                .flatten()
                                .map_or(Cell::Empty, Cell::Date)
                        } else {
                            r.try_get::<Option<String>, _>(*k).ok().flatten().into()
                        }
                    })
                    .collect()
            })
            .collect(),
        archival: false,
    })
}

/// Il testo di una cella, come lo legge chi guarda: date all'italiana, importi in euro.
pub(crate) fn text(cell: &Cell) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(t) => t.clone(),
        Cell::Date(d) => d.format("%d/%m/%Y").to_string(),
        Cell::Money(c) => {
            let sign = if *c < 0 { "-" } else { "" };
            format!("{sign}{},{:02}", c.abs() / 100, c.abs() % 100)
        }
    }
}

/// Un numero scritto all'italiana (`1.234,50`), per ordinare gli importi scritti come testo.
fn number(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches('€').trim();
    if t.is_empty()
        || !t
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
    {
        return None;
    }
    t.replace('.', "").replace(',', ".").parse().ok()
}

/// Ordine fra due celle della stessa colonna; le vuote vanno sempre in fondo.
fn compare(a: &Cell, b: &Cell, desc: bool) -> Ordering {
    let order = match (a, b) {
        (Cell::Empty, Cell::Empty) => return Ordering::Equal,
        (Cell::Empty, _) => return Ordering::Greater,
        (_, Cell::Empty) => return Ordering::Less,
        (Cell::Date(x), Cell::Date(y)) => x.cmp(y),
        (Cell::Money(x), Cell::Money(y)) => x.cmp(y),
        (x, y) => {
            let (x, y) = (text(x), text(y));
            match (number(&x), number(&y)) {
                (Some(m), Some(n)) => m.partial_cmp(&n).unwrap_or(Ordering::Equal),
                _ => x.to_lowercase().cmp(&y.to_lowercase()),
            }
        }
    };
    if desc { order.reverse() } else { order }
}

/// Ricerca, ordine e colonne scelte applicati all'elenco costruito.
pub(crate) fn shape(mut t: Table, p: &ListParams) -> Table {
    if let Some(q) =
        p.q.as_deref()
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty())
    {
        t.rows
            .retain(|r| r.iter().any(|c| text(c).to_lowercase().contains(&q)));
    }
    if let Some(sort) = p.sort.as_deref().filter(|s| !s.is_empty()) {
        let (desc, header) = match sort.strip_prefix('-') {
            Some(h) => (true, h),
            None => (false, sort),
        };
        if let Some(i) = t.headers.iter().position(|h| h == header) {
            t.rows.sort_by(|a, b| {
                compare(
                    a.get(i).unwrap_or(&Cell::Empty),
                    b.get(i).unwrap_or(&Cell::Empty),
                    desc,
                )
            });
        }
    }
    let chosen: Vec<usize> = p
        .columns
        .as_deref()
        .unwrap_or_default()
        .split('|')
        .filter_map(|c| t.headers.iter().position(|h| h == c.trim()))
        .collect();
    if !chosen.is_empty() {
        t.headers = chosen.iter().map(|&i| t.headers[i].clone()).collect();
        t.rows = t
            .rows
            .into_iter()
            .map(|r| {
                chosen
                    .iter()
                    .map(|&i| r.get(i).cloned().unwrap_or(Cell::Empty))
                    .collect()
            })
            .collect();
    }
    t
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ListInfo {
    pub code: String,
    /// Nome in italiano; l'interfaccia lo traduce dal codice.
    pub label: String,
    pub filters: Vec<String>,
    pub required: Vec<String>,
}

/// Gli elenchi che l'account può esportare.
#[utoipa::path(get, path = "/lists", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Vec<ListInfo>)))]
pub async fn catalog(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<ListInfo>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let mut out = vec![];
    for l in LISTS {
        if current.tenant.backoffice && has(&mut tx, current.id, l.permission).await? {
            out.push(ListInfo {
                code: l.code.into(),
                label: l.label.into(),
                filters: l.filters.iter().map(|f| (*f).into()).collect(),
                required: l.required.iter().map(|f| (*f).into()).collect(),
            });
        }
    }
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ListPreview {
    /// Tutte le intestazioni dell'elenco, per scegliere colonne e ordine.
    pub all_headers: Vec<String>,
    /// Le intestazioni scelte.
    pub headers: Vec<String>,
    /// Le prime righe, già cercate, ordinate e con le colonne scelte.
    pub rows: Vec<Vec<String>>,
    /// Quante righe ha il file.
    pub total: usize,
}

const PREVIEW_ROWS: usize = 20;

async fn prepare(
    state: &AppState,
    current: &CurrentAccount,
    code: &str,
    p: &ListParams,
) -> Result<(Table, Vec<String>), AppError> {
    let list = info(code)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, list.permission).await?;
    let locale = current.tenant.default_locale.clone();
    let table = build(&mut tx, Some(current), &locale, code, p).await?;
    tx.commit().await?;
    let all = table.headers.clone();
    Ok((shape(table, p), all))
}

/// Anteprima di un elenco con i filtri, la ricerca, l'ordine e le colonne scelte. Permesso
/// dell'elenco (es. `ledger.manage` per la prima nota).
#[utoipa::path(get, path = "/lists/{code}/preview", tag = "exports",
    params(("code" = String, Path), ListParams), security(("session" = [])),
    responses((status = 200, body = ListPreview),
              (status = 400, body = ErrorBody, description = "`export.invalid` (con `detail`)")))]
pub async fn preview(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
    Query(p): Query<ListParams>,
) -> Result<Json<ListPreview>, AppError> {
    let (table, all_headers) = prepare(&state, &current, &code, &p).await?;
    Ok(Json(ListPreview {
        all_headers,
        total: table.rows.len(),
        rows: table
            .rows
            .iter()
            .take(PREVIEW_ROWS)
            .map(|r| r.iter().map(text).collect())
            .collect(),
        headers: table.headers,
    }))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct FileQuery {
    /// `xlsx` (predefinito), `csv` o `pdf`.
    #[param(value_type = Option<String>)]
    pub format: Option<FileFormat>,
}

/// L'elenco come file. Permesso dell'elenco; l'esportazione resta nel registro delle attività.
#[utoipa::path(get, path = "/lists/{code}/file", tag = "exports",
    params(("code" = String, Path), ListParams, FileQuery), security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`export.invalid` (con `detail`)")))]
pub async fn file(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
    Query(p): Query<ListParams>,
    Query(f): Query<FileQuery>,
) -> Result<Response, AppError> {
    let (table, _) = prepare(&state, &current, &code, &p).await?;
    let mut tx = current.begin(&state.pool).await?;
    sqlx::query(
        "insert into audit_log (account_id, action, entity, after) values ($1, 'export', 'list', $2)",
    )
    .bind(current.id)
    .bind(json!({"list": code, "rows": table.rows.len(), "filters": p}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let label = info(&code)?.label;
    table
        .download(
            f.format.unwrap_or(FileFormat::Xlsx),
            state.pdf_service.as_deref(),
            label,
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table {
            name: "prova".into(),
            headers: vec!["Nome".into(), "Importo".into(), "Data".into()],
            rows: vec![
                vec![
                    Cell::Text("bea".into()),
                    Cell::Text("1.200,00".into()),
                    Cell::Empty,
                ],
                vec![
                    Cell::Text("Ada".into()),
                    Cell::Text("90,50".into()),
                    Cell::Date(NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()),
                ],
                vec![
                    Cell::Text("Carlo".into()),
                    Cell::Empty,
                    Cell::Date(NaiveDate::from_ymd_opt(2025, 3, 1).unwrap()),
                ],
            ],
            archival: false,
        }
    }

    fn params(q: &str, sort: &str, columns: &str) -> ListParams {
        ListParams {
            q: Some(q.into()),
            sort: Some(sort.into()),
            columns: Some(columns.into()),
            ..Default::default()
        }
    }

    #[test]
    fn importi_scritti_come_testo_in_ordine_di_valore() {
        let t = shape(table(), &params("", "-Importo", "Nome"));
        let names: Vec<String> = t.rows.iter().map(|r| text(&r[0])).collect();
        assert_eq!(names, ["bea", "Ada", "Carlo"], "le vuote in fondo");
        assert_eq!(t.headers, ["Nome"]);
    }

    #[test]
    fn date_in_ordine_e_ricerca_in_tutte_le_colonne() {
        let t = shape(table(), &params("", "Data", "Data|Nome|sconosciuta"));
        assert_eq!(t.headers, ["Data", "Nome"]);
        assert_eq!(text(&t.rows[0][1]), "Carlo");
        let found = shape(table(), &params("01/03/2026", "", ""));
        assert_eq!(found.rows.len(), 1);
        assert_eq!(found.headers.len(), 3, "senza scelta restano tutte");
    }
}
