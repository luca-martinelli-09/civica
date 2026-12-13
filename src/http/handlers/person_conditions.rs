//! Le condizioni sulla persona per l'editor delle regole: il catalogo dei campi con il JSON
//! Schema, e la prova di una condizione su una persona.

use laravel::http::Json;
use serde::Serialize;
use serde_json::Value;

use crate::actions::conditions::{CatalogField, catalog, json_schema};
use crate::auth::CurrentAccount;
use crate::permissions::PERSON_READ;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Catalog {
    pub fields: Vec<CatalogField>,
    /// JSON Schema della grammatica con i campi di questo ente.
    #[schema(value_type = Object)]
    pub schema: Value,
}

/// Campi che le condizioni sulla persona possono usare, con il JSON Schema. Permesso `person.read`.
#[utoipa::path(get, path = "/conditions/person", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Catalog)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Catalog>> {
    current.require(PERSON_READ).await?;
    let fields = catalog(&current.tenant.default_locale).await?;
    let schema = json_schema(&fields);
    Ok(Json(Catalog { fields, schema }))
}
