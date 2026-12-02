//! Il JSON Schema del formato YAML della configurazione, per validare un file anche fuori dalla
//! piattaforma.

use laravel::http::Json;
use serde_json::Value;

use crate::config_io;

/// JSON Schema del formato YAML, per validare un file anche fuori dalla piattaforma.
#[utoipa::path(get, path = "/config/schema", tag = "structure",
    responses((status = 200, description = "JSON Schema", body = Object)))]
pub async fn show() -> Json<Value> {
    Json(config_io::json_schema())
}
