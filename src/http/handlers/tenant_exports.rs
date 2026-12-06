//! Esportazione completa dell'ente in formato aperto (GDPR, portabilità; analisi §13): un file ZIP
//! con un file JSON Lines per ogni tabella dei dati dell'ente, letto con la RLS dell'ente, e un
//! `manifest.json` con conteggi e colonne escluse. Restano fuori sessioni e token, segreti e dati
//! cifrati con la chiave dell'ente (password, IBAN, segnalazioni), che senza la chiave non servono.
//! Funziona anche in sola lettura.

use std::io::Write;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::actions::gdpr::{SKIP_COLUMNS, SKIP_TABLES, exported};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::permissions::DATA_EXPORT;
use crate::sql::Fetch as _;

/// Le righe della piattaforma che riguardano l'ente.
const PLATFORM: &[(&str, &str)] = &[
    (
        "platform_support_access",
        "select to_jsonb(s) - 'handoff_hash' from platform.support_access s where s.tenant_id = $1",
    ),
    (
        "platform_tenant_domain",
        "select to_jsonb(d) from platform.tenant_domain d where d.tenant_id = $1",
    ),
];

/// Tutti i dati dell'ente in un ZIP di file JSON Lines. Permesso `data.export`.
#[utoipa::path(get, path = "/tenant-export", tag = "structure", security(("session" = [])),
    responses((status = 200, description = "ZIP", content_type = "application/zip")))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Response> {
    current.require(DATA_EXPORT).await?;
    // SQL: catalogo del database (`information_schema`, nomi `sql_identifier` portati a testo)
    let tables: Vec<String> = crate::sql::query(
        "select c.table_name::text from information_schema.columns c
         join information_schema.tables t on t.table_schema = c.table_schema and t.table_name = c.table_name
         where c.table_schema = 'public' and c.column_name = 'tenant_id' and t.table_type = 'BASE TABLE'
         order by 1",
    ).scalar_all()
    .await?;
    let skip: Vec<String> = SKIP_COLUMNS.iter().map(|c| (*c).to_owned()).collect();
    let internal = |e: std::io::Error| AppError::Internal(e.to_string());
    let zipped = |e: zip::result::ZipError| AppError::Internal(e.to_string());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut counts = serde_json::Map::new();
    let mut excluded = serde_json::Map::new();
    for table in tables.iter().filter(|t| !SKIP_TABLES.contains(&t.as_str())) {
        // SQL: catalogo del database, come sopra
        let cut: Vec<String> = crate::sql::query(
            "select column_name::text from information_schema.columns
             where table_schema = 'public' and table_name = $1 and column_name = any($2)
               and data_type <> 'boolean'",
        )
        .bind(table)
        .bind(&skip)
        .scalar_all()
        .await?;
        // il nome viene dal catalogo del database, non dalla richiesta
        // SQL: ogni riga come jsonb (`to_jsonb`) senza le colonne escluse
        let rows: Vec<Value> = crate::sql::query_built(&format!(
            "select to_jsonb(r) - $1::text[] - 'tenant_id' from public.\"{table}\" r"
        ))
        .bind(&cut)
        .scalar_all()
        .await?;
        zip.start_file(format!("{table}.jsonl"), options)
            .map_err(zipped)?;
        for row in &rows {
            serde_json::to_writer(&mut zip, row).map_err(|e| AppError::Internal(e.to_string()))?;
            zip.write_all(b"\n").map_err(internal)?;
        }
        counts.insert(table.clone(), json!(rows.len()));
        if !cut.is_empty() {
            excluded.insert(table.clone(), json!(cut));
        }
    }
    for (name, sql) in PLATFORM {
        // SQL: righe della piattaforma come jsonb (`to_jsonb`)
        let rows: Vec<Value> = crate::sql::query_built(sql)
            .bind(current.tenant.id)
            .scalar_all()
            .await?;
        zip.start_file(format!("{name}.jsonl"), options)
            .map_err(zipped)?;
        for row in &rows {
            serde_json::to_writer(&mut zip, row).map_err(|e| AppError::Internal(e.to_string()))?;
            zip.write_all(b"\n").map_err(internal)?;
        }
        counts.insert((*name).to_owned(), json!(rows.len()));
    }
    zip.start_file("manifest.json", options).map_err(zipped)?;
    serde_json::to_writer_pretty(
        &mut zip,
        &json!({
            "tenant": current.tenant.slug,
            "name": current.tenant.name,
            "exported_at": chrono::Utc::now(),
            "format": crate::support::EXPORT_FORMAT,
            "description": "JSON Lines, un file per tabella; istanti ISO 8601 in UTC, importi in centesimi",
            "rows": counts,
            "excluded_columns": excluded,
            "excluded_tables": SKIP_TABLES,
        }),
    )
    .map_err(|e| AppError::Internal(e.to_string()))?;
    let bytes = zip.finish().map_err(zipped)?.into_inner();
    exported(current.id, "tenant", current.tenant.id).await?;
    let name = format!(
        "{}-{}.zip",
        current.tenant.slug,
        crate::tenancy::today_offline()
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}
