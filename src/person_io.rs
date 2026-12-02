//! Esportazione dell'elenco delle persone (CSV o Excel, colonne scelte) e import da file con
//! anteprima degli errori riga per riga. Ogni esportazione lascia una riga nel registro.

use crate::State;
use axum::Json;
use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::custom_fields::{self, FieldDef, FieldType, PrivacyClass};
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::i18n;
use crate::permissions::{PERSON_READ, PERSON_WRITE};
use crate::persons::{LIST_FILTER, PersonInput, Sex, order_by, search_words, validate};
use crate::tabular::{Cell, FileFormat, Table, parse_date, read};

/// Colonne esportabili, nell'ordine predefinito.
pub const COLUMNS: &[&str] = &[
    "last_name",
    "first_name",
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

/// Colonna dell'esportazione: un campo della scheda o un campo personalizzato.
enum Column<'a> {
    Base(&'static str),
    Custom(&'a FieldDef),
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    #[param(inline)]
    pub format: FileFormat,
    /// Colonne separate da virgola, fra quelle di `COLUMNS` e `custom.<chiave>` per i campi
    /// personalizzati leggibili (mai i dati particolari); vuoto = tutte quelle di `COLUMNS`.
    pub columns: Option<String>,
    /// Stessa ricerca e ordine dell'elenco.
    pub q: Option<String>,
    pub sort: Option<String>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LabelsQuery {
    /// Stessa ricerca e ordine dell'elenco.
    pub q: Option<String>,
    pub sort: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AddressLabel {
    pub id: Uuid,
    pub name: String,
    pub street: String,
    /// CAP, comune e provincia.
    pub place: String,
    /// Solo fuori dall'Italia.
    pub country: Option<String>,
}

/// Le etichette delle voci delle liste di valori, per lista e codice.
pub(crate) async fn option_labels(
    conn: &mut PgConnection,
    locale: &str,
) -> Result<HashMap<(Uuid, String), String>, AppError> {
    Ok(sqlx::query_as::<_, (Uuid, String, String)>(
        "select option_list_id, code, coalesce(label_i18n ->> $1, label_i18n ->> 'it') from option_item",
    )
    .bind(locale)
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(|(l, c, label)| ((l, c), label))
    .collect())
}

/// Il valore di un campo personalizzato in una cella: date come date, sì/no, etichette delle voci.
pub(crate) fn custom_cell(
    locale: &str,
    labels: &HashMap<(Uuid, String), String>,
    f: &FieldDef,
    value: &serde_json::Value,
) -> Cell {
    let label = |code: &serde_json::Value| {
        let code = code.as_str().unwrap_or_default().to_owned();
        f.option_list_id
            .and_then(|l| labels.get(&(l, code.clone())).cloned())
            .unwrap_or(code)
    };
    match value {
        serde_json::Value::Null => Cell::Empty,
        serde_json::Value::String(s) if f.field_type == FieldType::Date => {
            Cell::from(chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        }
        serde_json::Value::Bool(b) => Cell::Text(i18n::t(
            locale,
            if *b { "value-yes" } else { "value-no" },
            &[],
        )),
        v if f.field_type == FieldType::Choice => Cell::Text(label(v)),
        serde_json::Value::Array(list) if f.field_type == FieldType::MultiChoice => {
            Cell::Text(list.iter().map(label).collect::<Vec<_>>().join(", "))
        }
        serde_json::Value::String(s) => Cell::Text(s.clone()),
        other => Cell::Text(other.to_string()),
    }
}

/// Le etichette degli indirizzi da stampare, con la ricerca e l'ordine dell'elenco: chi ha via e
/// comune. Resta nel registro come un'esportazione. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/labels", tag = "persons", params(LabelsQuery), security(("session" = [])),
    responses((status = 200, body = Vec<AddressLabel>), (status = 403, body = ErrorBody)))]
pub async fn labels(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(query): Query<LabelsQuery>,
) -> Result<Json<Vec<AddressLabel>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows: Vec<AddressLabel> = sqlx::query_as(&format!(
        "select id, concat_ws(' ', first_name, last_name) as name, street,
                concat_ws(' ', postal_code, city, '(' || province || ')') as place,
                nullif(country, 'IT') as country
         from person where {LIST_FILTER} and street is not null and city is not null order by {}",
        order_by(query.sort.as_deref())
    ))
    .bind(search_words(query.q.as_deref()))
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "insert into audit_log (account_id, action, entity, after) values ($1, 'export', 'person', $2)",
    )
    .bind(current.id)
    .bind(json!({"labels": rows.len(), "q": query.q}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// La tabella delle persone con le colonne, la ricerca e l'ordine dati, senza permessi né
/// transazione: senza account solo le colonne di `COLUMNS`.
pub(crate) async fn people_table(
    conn: &mut PgConnection,
    current: Option<&CurrentAccount>,
    locale: &str,
    columns: Option<&str>,
    q: Option<&str>,
    sort: Option<&str>,
) -> Result<Table, AppError> {
    // campi personalizzati esportabili: quelli che l'account legge, mai i dati particolari
    let custom: Vec<FieldDef> = match current {
        Some(current) => {
            let all = custom_fields::defs(&mut *conn, locale).await?;
            custom_fields::readable(&mut *conn, current, all)
                .await?
                .into_iter()
                .filter(|f| f.privacy_class != PrivacyClass::Special)
                .collect()
        }
        None => vec![],
    };
    let columns: Vec<Column> = match columns.map(str::trim) {
        None | Some("") => COLUMNS.iter().map(|c| Column::Base(c)).collect(),
        // tutte, anche i campi personalizzati che l'account legge (il catalogo delle esportazioni)
        Some("*") => COLUMNS
            .iter()
            .map(|c| Column::Base(c))
            .chain(custom.iter().map(Column::Custom))
            .collect(),
        Some(list) => list
            .split(',')
            .map(|c| {
                let c = c.trim();
                match c.strip_prefix("custom.") {
                    Some(key) => custom.iter().find(|f| f.key == key).map(Column::Custom),
                    None => COLUMNS.iter().find(|k| **k == c).map(|k| Column::Base(k)),
                }
                .ok_or(AppError::ColumnUnknown)
            })
            .collect::<Result<_, _>>()?,
    };
    let base: Vec<&str> = columns
        .iter()
        .filter_map(|c| match c {
            Column::Base(k) => Some(*k),
            Column::Custom(_) => None,
        })
        .chain(["custom"])
        .collect();
    let words = search_words(q);
    // le colonne vengono solo da COLUMNS: nessun testo dell'utente nella query
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(&format!(
        "select to_jsonb(p) from (select {} from person where {LIST_FILTER} order by {}) p",
        base.join(", "),
        order_by(sort)
    ))
    .bind(&words)
    .fetch_all(&mut *conn)
    .await?;
    let labels = option_labels(&mut *conn, locale).await?;
    Ok(Table {
        name: format!(
            "{}-{}",
            i18n::t(locale, "export-persons", &[]),
            crate::tenancy::today_offline()
        ),
        headers: columns
            .iter()
            .map(|c| match c {
                Column::Base(k) => i18n::t(locale, &format!("col-{}", k.replace('_', "-")), &[]),
                Column::Custom(f) => f.label.clone(),
            })
            .collect(),
        rows: rows
            .iter()
            .map(|row| {
                columns
                    .iter()
                    .map(|c| match c {
                        Column::Base("birth_date") => {
                            Cell::from(row["birth_date"].as_str().and_then(|s| {
                                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
                            }))
                        }
                        Column::Base(k) => match &row[*k] {
                            serde_json::Value::Null => Cell::Empty,
                            serde_json::Value::String(s) => Cell::Text(s.clone()),
                            other => Cell::Text(other.to_string()),
                        },
                        Column::Custom(f) => {
                            custom_cell(locale, &labels, f, &row["custom"][f.key.as_str()])
                        }
                    })
                    .collect()
            })
            .collect(),
        archival: false,
    })
}

/// Elenco delle persone in CSV o Excel, con la ricerca dell'elenco. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/export", tag = "persons", params(ExportQuery), security(("session" = [])),
    responses((status = 200, description = "File da scaricare", content_type = "application/octet-stream"),
              (status = 400, body = ErrorBody, description = "`export.column_unknown`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn export(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let locale = current.tenant.default_locale.clone();
    let table = people_table(
        &mut tx,
        Some(&current),
        &locale,
        query.columns.as_deref(),
        query.q.as_deref(),
        query.sort.as_deref(),
    )
    .await?;
    // gli stessi codici di colonna di people_table, che li ha già controllati
    let names: Vec<String> = match query.columns.as_deref().map(str::trim) {
        None | Some("") => COLUMNS.iter().map(|c| (*c).to_owned()).collect(),
        Some(list) => list.split(',').map(|c| c.trim().to_owned()).collect(),
    };
    sqlx::query(
        "insert into audit_log (account_id, action, entity, after) values ($1, 'export', 'person', $2)",
    )
    .bind(current.id)
    .bind(json!({"columns": names, "rows": table.rows.len(), "q": query.q, "format": query.format}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    table
        .download(
            query.format,
            state.pdf_service.as_deref(),
            &i18n::t(&locale, "export-persons-title", &[]),
        )
        .await
}

// ───────────────────────── Import ─────────────────────────

/// Intestazione normalizzata (minuscolo, senza accenti né separatori).
pub(crate) fn header_key(header: &str) -> String {
    header
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' => 'a',
            'è' | 'é' => 'e',
            'ì' => 'i',
            'ò' => 'o',
            'ù' => 'u',
            '_' | '-' | '.' => ' ',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Campo della scheda a cui corrisponde un'intestazione del file.
pub(crate) fn field_for(header: &str) -> Option<&'static str> {
    Some(match header_key(header).as_str() {
        "nome" | "first name" | "firstname" | "given name" => "first_name",
        "cognome" | "last name" | "lastname" | "surname" | "family name" => "last_name",
        "codice fiscale" | "cf" | "c f" | "codicefiscale" | "tax code" => "tax_code",
        "data di nascita" | "data nascita" | "nascita" | "nato il" | "birth date"
        | "date of birth" => "birth_date",
        "sesso" | "sex" | "genere" => "sex",
        "luogo di nascita" | "comune di nascita" | "nato a" | "birth place" => "birth_place",
        "email" | "e mail" | "mail" | "posta elettronica" => "email",
        "telefono" | "cellulare" | "tel" | "cell" | "phone" | "mobile" => "phone",
        "indirizzo" | "via" | "address" | "street" | "residenza" => "street",
        "cap" | "postal code" | "zip" | "codice postale" => "postal_code",
        "comune" | "citta" | "city" | "localita" => "city",
        "provincia" | "prov" | "province" => "province",
        "paese" | "nazione" | "country" | "stato" => "country",
        "cittadinanza" | "citizenship" | "nazionalita" => "citizenship",
        _ => return None,
    })
}

pub(crate) fn text(cell: &Cell) -> Option<String> {
    match cell {
        Cell::Empty => None,
        Cell::Text(t) => Some(t.clone()),
        Cell::Date(d) => Some(d.format("%d/%m/%Y").to_string()),
        Cell::Money(c) => Some(format!("{:.2}", *c as f64 / 100.0)),
    }
}

/// Una riga del file come dati della scheda; gli errori di forma (data illeggibile) a parte.
pub(crate) fn row_input(
    fields: &[Option<&'static str>],
    row: &[Cell],
) -> Result<PersonInput, AppError> {
    let mut p = PersonInput::default();
    for (field, cell) in fields.iter().zip(row) {
        let Some(field) = field else { continue };
        let value = text(cell);
        match *field {
            "first_name" => p.first_name = value.unwrap_or_default(),
            "last_name" => p.last_name = value.unwrap_or_default(),
            "tax_code" => p.tax_code = value,
            "birth_date" => {
                p.birth_date = match cell {
                    Cell::Date(d) => Some(crate::support::time::from_naive(*d)),
                    Cell::Empty => None,
                    Cell::Text(t) => Some(crate::support::time::from_naive(
                        parse_date(t).ok_or(AppError::DateUnreadable)?,
                    )),
                    Cell::Money(_) => return Err(AppError::DateUnreadable),
                }
            }
            "sex" => {
                p.sex = match value.as_deref().map(|s| s.trim().to_uppercase()) {
                    Some(s) if s.starts_with('F') => Some(Sex::F),
                    Some(s) if s.starts_with('M') => Some(Sex::M),
                    _ => None,
                }
            }
            "birth_place" => p.birth_place = value,
            "email" => p.email = value,
            "phone" => p.phone = value,
            "street" => p.street = value,
            "postal_code" => p.postal_code = value,
            "city" => p.city = value,
            "province" => p.province = value,
            "country" => p.country = value,
            "citizenship" => p.citizenship = value,
            _ => {}
        }
    }
    Ok(p)
}

/// Valida la persona di una riga importata. Un codice fiscale che non supera il controllo non
/// scarta la persona: torna a parte, da salvare "da verificare".
pub(crate) fn checked(
    p: PersonInput,
    today: chrono::NaiveDate,
) -> Result<(PersonInput, Option<String>), AppError> {
    let code = p.tax_code.as_deref().map(crate::tax_code::normalize);
    match validate(p.clone(), today) {
        Err(AppError::TaxCodeInvalid | AppError::TaxCodeMismatch)
            if code.as_ref().is_some_and(|c| {
                (1..=20).contains(&c.len()) && c.chars().all(|ch| ch.is_ascii_alphanumeric())
            }) =>
        {
            let p = validate(
                PersonInput {
                    tax_code: None,
                    ..p
                },
                today,
            )?;
            Ok((p, code))
        }
        other => other.map(|p| (p, None)),
    }
}

/// Crea la persona di una riga importata, con l'eventuale codice fiscale da verificare.
pub(crate) async fn insert_checked(
    conn: &mut sqlx::PgConnection,
    p: PersonInput,
    unverified: Option<&str>,
) -> Result<Uuid, AppError> {
    let id = crate::persons::insert(conn, p).await?;
    if let Some(raw) = unverified {
        sqlx::query("update person set tax_code = $2, tax_code_status = 'to_verify' where id = $1")
            .bind(id)
            .bind(raw)
            .execute(&mut *conn)
            .await?;
    }
    events::emit(
        conn,
        "person.created",
        "person",
        id,
        json!({"source": "import"}),
    )
    .await?;
    Ok(id)
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImportQuery {
    /// `true`: solo anteprima, non salva nulla.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportRow {
    /// Riga del file (la prima riga dei dati è la 2).
    pub line: usize,
    pub first_name: String,
    pub last_name: String,
    pub tax_code: Option<String>,
    /// Codice di errore (come quelli dell'API); assente = la riga si importa.
    pub error: Option<String>,
    /// La riga si importa ma va sistemata: `person.tax_code_to_verify`.
    pub warning: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportColumn {
    /// Intestazione nel file.
    pub header: String,
    /// Campo della scheda, uno di quelli dell'esportazione.
    pub field: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportReport {
    /// Colonne riconosciute.
    pub columns: Vec<ImportColumn>,
    /// Intestazioni non riconosciute: quelle colonne non si importano.
    pub ignored_columns: Vec<String>,
    pub rows: Vec<ImportRow>,
    /// Righe senza errori (create, se non è un'anteprima).
    pub valid: usize,
    pub created: usize,
}

/// Importa persone da un file CSV o XLSX (prima riga: intestazioni). Prima un'anteprima con
/// `dry_run=true`; poi lo stesso file crea le righe valide e salta le altre. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/import", tag = "persons", params(ImportQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    security(("session" = [])),
    responses((status = 200, body = ImportReport),
              (status = 400, body = ErrorBody, description = "`import.unreadable`, `import.no_name_columns`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn import(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(query): Query<ImportQuery>,
    body: Bytes,
) -> Result<Json<ImportReport>, AppError> {
    // il permesso prima di leggere il file: leggerlo costa
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let table = read(&body)?;
    let Some((headers, data)) = table.split_first() else {
        return Err(AppError::ImportUnreadable);
    };
    let headers: Vec<String> = headers
        .iter()
        .map(|h| text(h).unwrap_or_default())
        .collect();
    let fields: Vec<Option<&'static str>> = headers.iter().map(|h| field_for(h)).collect();
    if !fields.contains(&Some("first_name")) || !fields.contains(&Some("last_name")) {
        return Err(AppError::ImportNoNames);
    }

    let existing: Vec<String> =
        sqlx::query_scalar("select tax_code from person where tax_code is not null")
            .fetch_all(&mut *tx)
            .await?;
    let mut seen: std::collections::HashSet<String> = existing.into_iter().collect();
    let today = crate::tenancy::today(&mut tx).await?;
    let (mut rows, mut valid, mut created) = (vec![], 0, 0);
    for (i, row) in data.iter().enumerate() {
        if row.iter().all(|c| *c == Cell::Empty) {
            continue;
        }
        let (checked, unverified) = match row_input(&fields, row).and_then(|p| checked(p, today)) {
            Ok((p, unverified)) => (Ok(p), unverified),
            Err(e) => (Err(e), None),
        };
        let (first, last) =
            fields
                .iter()
                .zip(row)
                .fold((String::new(), String::new()), |acc, (f, c)| match f {
                    Some("first_name") => (text(c).unwrap_or_default(), acc.1),
                    Some("last_name") => (acc.0, text(c).unwrap_or_default()),
                    _ => acc,
                });
        let (tax_code, error) = match checked {
            Ok(p) => {
                let code = p.tax_code.clone().or_else(|| unverified.clone());
                if code.as_ref().is_some_and(|c| !seen.insert(c.clone())) {
                    (code, Some(AppError::TaxCodeTaken.code().to_owned()))
                } else {
                    valid += 1;
                    if !query.dry_run {
                        insert_checked(&mut tx, p, unverified.as_deref()).await?;
                        created += 1;
                    }
                    (code, None)
                }
            }
            Err(e) => (None, Some(e.code().to_owned())),
        };
        rows.push(ImportRow {
            line: i + 2,
            first_name: first,
            last_name: last,
            warning: (error.is_none() && unverified.is_some())
                .then(|| "person.tax_code_to_verify".to_owned()),
            tax_code,
            error,
        });
    }
    tx.commit().await?;
    Ok(Json(ImportReport {
        columns: headers
            .iter()
            .zip(&fields)
            .filter_map(|(h, f)| {
                f.map(|f| ImportColumn {
                    header: h.clone(),
                    field: f.to_owned(),
                })
            })
            .collect(),
        ignored_columns: headers
            .iter()
            .zip(&fields)
            .filter(|(h, f)| f.is_none() && !h.is_empty())
            .map(|(h, _)| h.clone())
            .collect(),
        rows,
        valid,
        created,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intestazioni_riconosciute() {
        assert_eq!(field_for(" Codice Fiscale "), Some("tax_code"));
        assert_eq!(field_for("Città"), Some("city"));
        assert_eq!(field_for("DATA_DI_NASCITA"), Some("birth_date"));
        assert_eq!(field_for("Numero tessera"), None);
    }
}
