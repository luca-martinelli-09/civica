//! Le condizioni sulla persona per l'editor delle regole: il catalogo dei campi con il JSON
//! Schema, e la prova di una condizione su una persona.

use laravel::http::Json;
use laravel::prelude::Valid;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::conditions::{
    CatalogField, ConditionError, catalog, evaluate, json_schema, person_facts, validate,
};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ConditionCheck {
    #[schema(value_type = Object)]
    pub condition: Value,
    /// Facoltativa: se c'è, la condizione si prova su questa persona (oggi).
    pub person_id: Option<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ConditionResult {
    /// Primo errore della condizione; assente = valida.
    pub error: Option<ConditionError>,
    /// Esito sulla persona indicata.
    pub result: Option<bool>,
    /// Valori usati per l'esito, per capire perché.
    #[schema(value_type = Object)]
    pub facts: Value,
}

/// Valida una condizione sulla persona e, se c'è una persona, ne mostra l'esito: l'anteprima
/// che l'editor delle regole mostra prima di salvare. Permesso `person.read`.
#[utoipa::path(post, path = "/conditions/person/check", tag = "structure", request_body = ConditionCheck,
    security(("session" = [])),
    responses((status = 200, body = ConditionResult), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn check(
    current: CurrentAccount,
    Valid(req): Valid<ConditionCheck>,
) -> laravel::Result<Json<ConditionResult>> {
    current.require(PERSON_READ).await?;
    let fields = catalog(&current.tenant.default_locale).await?;
    let error = validate(&req.condition, &fields).err();
    let (result, facts) = match (req.person_id, &error) {
        (Some(person), None) => {
            let today = crate::tenancy::today().await?;
            let facts = person_facts(person, today).await?;
            (Some(evaluate(&req.condition, &facts)), json!(facts))
        }
        _ => (None, json!({})),
    };
    Ok(Json(ConditionResult {
        error,
        result,
        facts,
    }))
}
