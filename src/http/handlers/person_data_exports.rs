//! Tutti i dati di una persona in un file JSON (diritto di accesso e portabilità).

use axum::http::header;
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use laravel::prelude::Params;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::gdpr::{SKIP_COLUMNS, SKIP_TABLES, exported, person_links};
use crate::actions::media::{self, Collection};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::permissions::DATA_EXPORT;

/// Tutti i dati di una persona in un file JSON (diritto di accesso e portabilità): la scheda e ogni
/// riga che la nomina, tabella per tabella, senza segreti e dati cifrati. Permesso `data.export`.
#[utoipa::path(get, path = "/persons/{person}/data-export", tag = "persons", params(("person" = uuid::Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "JSON", content_type = "application/json"), (status = 404, body = crate::error::ErrorBody)))]
pub async fn show(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<Response> {
    current.require(DATA_EXPORT).await?;
    let skip: Vec<String> = SKIP_COLUMNS.iter().map(|c| (*c).to_owned()).collect();
    let mut person = crate::actions::data::person_data_exports::person(id, &skip)
        .await?
        .ok_or(AppError::NotFound)?;
    // la foto fa parte dei dati: come data URL, perché il file è un solo JSON
    // un file mancante sul disco non blocca la richiesta d'accesso
    person["photo"] = match media::first(Collection::PartyPhoto, id).await? {
        Some(m) => match media::read(&m).await {
            Ok(bytes) => json!(format!(
                "data:{};base64,{}",
                m.content_type,
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )),
            Err(e) => {
                tracing::warn!(media = %m.id, error = %e, "foto non letta nell'esportazione");
                Value::Null
            }
        },
        None => Value::Null,
    };
    // dei campi aggiuntivi, quelli che chi esporta può leggere
    let readable = crate::actions::custom_fields::visible_values(&current, "person").await?;
    if let Some(custom) = person["custom"].as_object_mut() {
        custom.retain(|key, _| readable.contains(key));
    }
    let hidden = crate::actions::data::tenant_exports::hidden_tables(current.id).await?;
    let mut related = serde_json::Map::new();
    for (table, column) in person_links().await? {
        // una segnalazione al responsabile della tutela non si rivela nemmeno qui
        if SKIP_TABLES.contains(&table.as_str())
            || hidden.contains(&table.as_str())
            || table == "safeguarding_report"
        {
            continue;
        }
        // tabella e colonna vengono dal catalogo del database, non dalla richiesta
        let cut = crate::actions::data::tenant_exports::excluded_columns(&table, &skip).await?;
        let rows = crate::actions::data::person_data_exports::related(
            &table, &column, id, &cut, current.id,
        )
        .await?;
        if !rows.is_empty() {
            related.insert(format!("{table}.{column}"), json!(rows));
        }
    }
    exported(current.id, "person", id).await?;
    let body = serde_json::to_vec_pretty(&json!({
        "format": crate::support::EXPORT_FORMAT,
        "exported_at": crate::support::time::now_utc(),
        "tenant": current.tenant.name,
        "person": person,
        "related": related,
        "note": "Righe che nominano la persona, per tabella e colonna; esclusi segreti e dati cifrati. Gli orari sono istanti UTC in ISO 8601 senza offset."
    }))
    .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"dati-persona-{id}.json\""),
            ),
        ],
        body,
    )
        .into_response())
}
