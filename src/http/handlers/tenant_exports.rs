//! Esportazione completa dell'ente in formato aperto (GDPR, portabilità; analisi §13): un file ZIP
//! con un file JSON Lines per ogni tabella dei dati dell'ente, letto con la RLS dell'ente, e un
//! `manifest.json` con conteggi e colonne escluse. Restano fuori sessioni e token, segreti e dati
//! cifrati con la chiave dell'ente (password, IBAN, segnalazioni), che senza la chiave non servono.
//! Funziona anche in sola lettura.

use std::io::Write;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::actions::data::tenant_exports::{self as data, PLATFORM};
use crate::actions::gdpr::{SKIP_COLUMNS, SKIP_TABLES, exported};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::permissions::DATA_EXPORT;

/// Tutti i dati dell'ente in un ZIP di file JSON Lines. Permesso `data.export`.
#[utoipa::path(get, path = "/tenant-export", tag = "structure", security(("session" = [])),
    responses((status = 200, description = "ZIP", content_type = "application/zip")))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Response> {
    current.require(DATA_EXPORT).await?;
    // tutto l'ente in memoria: poche volte all'ora, e poche insieme in tutto il server
    crate::guard::at_most(&format!("tenant-export|{}", current.tenant.id), 3600, 10).await?;
    let _turn = crate::guard::slow_turn()?;
    let tables = data::tenant_tables().await?;
    let skip: Vec<String> = SKIP_COLUMNS.iter().map(|c| (*c).to_owned()).collect();
    let internal = |e: std::io::Error| AppError::Internal(e.to_string());
    let zipped = |e: zip::result::ZipError| AppError::Internal(e.to_string());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut counts = serde_json::Map::new();
    let mut excluded = serde_json::Map::new();
    let hidden = data::hidden_tables(current.id).await?;
    // nell'audit le note e le segnalazioni restano senza testo: la visibilità è della riga, non dell'audit
    let silent = [hidden.as_slice(), &["person_note", "safeguarding_report"]].concat();
    for table in tables
        .iter()
        .filter(|t| !SKIP_TABLES.contains(&t.as_str()) && !hidden.contains(&t.as_str()))
    {
        let mut cut = data::excluded_columns(table, &skip).await?;
        if table == "safeguarding_report" {
            // chi ha segnalato lo sa solo il responsabile della tutela
            cut.push("reporter_person_id".into());
        }
        // il nome viene dal catalogo del database, non dalla richiesta
        let rows = data::table_rows(table, &cut, current.id, &silent).await?;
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
        let rows = data::platform_rows(sql, current.tenant.id).await?;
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
            "exported_at": crate::support::time::now_utc(),
            "format": crate::support::EXPORT_FORMAT,
            "description": "JSON Lines, un file per tabella; istanti ISO 8601 in UTC, importi in centesimi",
            "rows": counts,
            "excluded_columns": excluded,
            "excluded_tables": ([SKIP_TABLES, hidden.as_slice()].concat()),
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
