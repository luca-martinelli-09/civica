//! Import di persone da un file CSV o XLSX, con l'anteprima degli errori riga per riga.

use crate::http::Query;
use axum::body::Bytes;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::person_io::{checked, field_for, insert_checked, row_input, text};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Person, PersonPolicy};
use crate::tabular::{Cell, read};

#[laravel::query]
#[derive(utoipa::IntoParams)]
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
pub async fn store(
    current: CurrentAccount,
    Query(query): Query<ImportQuery>,
    body: Bytes,
) -> laravel::Result<Json<ImportReport>> {
    // il permesso prima di leggere il file: leggerlo costa
    current.authorize(PersonPolicy::create, ()).await?;
    let table = read(&body)?;
    let Some((headers, data)) = table.split_first() else {
        return Err(AppError::ImportUnreadable.into());
    };
    let headers: Vec<String> = headers
        .iter()
        .map(|h| text(h).unwrap_or_default())
        .collect();
    let fields: Vec<Option<&'static str>> = headers.iter().map(|h| field_for(h)).collect();
    if !fields.contains(&Some("first_name")) || !fields.contains(&Some("last_name")) {
        return Err(AppError::ImportNoNames.into());
    }

    let existing = Person::query()
        .filter(Person::tax_code.is_not_null())
        .pluck(Person::tax_code)
        .await?;
    let mut seen: std::collections::HashSet<String> = existing.into_iter().flatten().collect();
    let today = crate::tenancy::today().await?;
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
                        insert_checked(p, unverified.as_deref()).await?;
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
