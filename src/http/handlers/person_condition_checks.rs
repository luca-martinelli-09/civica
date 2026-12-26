//! La prova di una condizione sulla persona: la validità e, per una persona, l'esito di oggi.

use crate::http::Valid;
use laravel::http::Json;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::conditions::{ConditionError, catalog, evaluate, person_facts, validate};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::PERSON_READ;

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
#[utoipa::path(post, path = "/conditions/person/checks", tag = "structure", request_body = ConditionCheck,
    security(("session" = [])),
    responses((status = 200, body = ConditionResult), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(req): Valid<ConditionCheck>,
) -> laravel::Result<Json<ConditionResult>> {
    current.require(PERSON_READ).await?;
    let fields = catalog(&current.tenant.default_locale).await?;
    let error = validate(&req.condition, &fields).err();
    let (result, facts) = match (req.person_id, &error) {
        (Some(person), None) => {
            let today = crate::tenancy::today().await?;
            let mut facts = person_facts(person, today).await?;
            let result = evaluate(&req.condition, &facts);
            // si mostrano solo i campi dell'elenco: un campo riservato sta fra i fatti ma non lì
            facts.retain(|key, _| {
                let name = key.split(':').next().unwrap_or(key);
                fields.iter().any(|f| f.field == name)
            });
            (Some(result), json!(facts))
        }
        _ => (None, json!({})),
    };
    Ok(Json(ConditionResult {
        error,
        result,
        facts,
    }))
}
