//! La configurazione dell'ente esportata in YAML: riferimenti per codice, niente dati delle
//! persone né segreti.

use crate::http::Query;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::actions::config::record;
use crate::auth::CurrentAccount;
use crate::config_io;
use crate::error::{AppError, ErrorBody};
use crate::permissions::CONFIG_EXPORT;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// Sezioni separate da virgola; assente = tutte.
    #[param(nullable)]
    pub sections: Option<String>,
}

/// Configurazione dell'ente in YAML: riferimenti per codice, niente dati delle persone né segreti.
/// Permesso `config.export`.
#[utoipa::path(get, path = "/config/export", tag = "structure", params(ExportQuery), security(("session" = [])),
    responses((status = 200, description = "File YAML", content_type = "application/yaml"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn show(
    current: CurrentAccount,
    Query(q): Query<ExportQuery>,
) -> laravel::Result<Response> {
    let only: Vec<String> = q
        .sections
        .map(|s| {
            s.split(',')
                .map(|x| x.trim().to_owned())
                .filter(|x| !x.is_empty())
                .collect()
        })
        .unwrap_or_default();
    current.require(CONFIG_EXPORT).await?;
    let mut doc = config_io::export(&only).await?;
    doc["exported_at"] = json!(crate::support::time::now_utc().to_rfc3339());
    let text =
        serde_norway::to_string(&yaml(&doc)).map_err(|e| AppError::Internal(e.to_string()))?;
    let mut sections: Vec<String> = doc
        .as_object()
        .map(|m| {
            m.keys()
                .filter(|k| !k.ends_with("_at") && *k != "format_version" && *k != "format")
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    // in ordine alfabetico, come con la mappa ordinata di serde_json prima di Laravel
    sections.sort();
    record("export", sections, &text, None, "valid", None, None).await?;
    let mut res = text.into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/yaml; charset=utf-8"),
    );
    let name = format!(
        "attachment; filename=\"configurazione-{}.yaml\"",
        current.tenant.slug
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&name).map_err(|e| AppError::Internal(e.to_string()))?,
    );
    Ok(res)
}

/// Il documento come valore YAML: con `arbitrary_precision` (accesa da Laravel) un numero di
/// serde_json si serializza come una mappa, e le chiavi seguono l'ordine d'inserimento. Qui i
/// numeri restano numeri e le chiavi vanno in ordine alfabetico, come prima.
fn yaml(v: &serde_json::Value) -> serde_norway::Value {
    use serde_json::Value as J;
    use serde_norway::Value as Y;
    match v {
        J::Null => Y::Null,
        J::Bool(b) => Y::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map(|i| Y::Number(i.into()))
            .or_else(|| n.as_u64().map(|u| Y::Number(u.into())))
            .unwrap_or_else(|| Y::Number(n.as_f64().unwrap_or(f64::NAN).into())),
        J::String(s) => Y::String(s.clone()),
        J::Array(items) => Y::Sequence(items.iter().map(yaml).collect()),
        J::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            Y::Mapping(
                keys.into_iter()
                    .map(|k| (Y::String(k.clone()), yaml(&map[k])))
                    .collect(),
            )
        }
    }
}
