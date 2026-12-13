//! Persone da e verso i file: la tabella dell'esportazione (anche dagli elenchi e dal worker),
//! le celle dei campi personalizzati, il riconoscimento delle intestazioni e il controllo delle
//! righe dell'import (anche dall'import guidato). Ogni esportazione lascia una riga nel registro.

use std::collections::HashMap;

use laravel::db::{self, values};
use laravel::model::update;
use serde_json::json;
use uuid::Uuid;

use crate::actions::custom_fields::{self, FieldDef, FieldType, PrivacyClass};
use crate::actions::persons::PersonInput;
use crate::actions::persons::{LIST_FILTER, order_by, search_words, validate};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::events;
use crate::i18n;
use crate::models::Sex;
use crate::models::{OptionItem, Person};
use crate::sql::Fetch as _;
use crate::tabular::{Cell, Table, parse_date};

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

/// Le etichette delle voci delle liste di valori, per lista e codice.
pub(crate) async fn option_labels(
    locale: &str,
) -> Result<HashMap<(Uuid, String), String>, AppError> {
    Ok(OptionItem::query()
        .get()
        .await?
        .into_iter()
        .map(|i| {
            let label = [locale, "it"]
                .into_iter()
                .find_map(|key| i.label_i18n.get(key)?.as_str())
                .unwrap_or_default()
                .to_owned();
            ((i.option_list_id, i.code), label)
        })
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

/// La tabella delle persone con le colonne, la ricerca e l'ordine dati, senza permessi né
/// transazione: senza account solo le colonne di `COLUMNS`.
pub(crate) async fn people_table(
    current: Option<&CurrentAccount>,
    locale: &str,
    columns: Option<&str>,
    q: Option<&str>,
    sort: Option<&str>,
) -> Result<Table, AppError> {
    // campi personalizzati esportabili: quelli che l'account legge, mai i dati particolari
    let custom: Vec<FieldDef> = match current {
        Some(current) => {
            let all = custom_fields::defs(locale).await?;
            custom_fields::readable(current, all)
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
    // SQL: le colonne scelte come jsonb (`to_jsonb`), col filtro e l'ordine dell'elenco
    let rows: Vec<serde_json::Value> = crate::sql::query_built(&format!(
        "select to_jsonb(p) from (select {} from person where {LIST_FILTER} order by {}) p",
        base.join(", "),
        order_by(sort)
    ))
    .bind(&words)
    .scalar_all()
    .await?;
    let labels = option_labels(locale).await?;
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

/// L'esportazione resta nel registro.
pub(crate) async fn export_logged(account: Uuid, after: serde_json::Value) -> Result<(), AppError> {
    db::table("audit_log")
        .insert(values! {
            account_id: account,
            action: "export",
            entity: "person",
            after: after,
        })
        .await?;
    Ok(())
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
        Cell::Money(c) => Some(format!(
            "{}{}.{:02}",
            if *c < 0 { "-" } else { "" },
            c.abs() / 100,
            c.abs() % 100
        )),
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
    p: PersonInput,
    unverified: Option<&str>,
) -> Result<Uuid, AppError> {
    let id = crate::actions::persons::insert(p).await?;
    if let Some(raw) = unverified {
        update!(Person::query().filter(Person::id.eq(id)) {
            tax_code: raw,
            tax_code_status: "to_verify",
        })
        .await?;
    }
    events::emit("person.created", "person", id, json!({"source": "import"})).await?;
    Ok(id)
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
