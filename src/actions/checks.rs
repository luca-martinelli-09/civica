//! Controlli di coerenza (analisi §17.1 regola 6): una condizione sulla grammatica unica che,
//! quando è vera, segnala un problema. Il livello va da `info` a `block`, predefinito `warn`;
//! `enforce_on` dice in quali operazioni il controllo interviene (presenze, convocazioni…).

use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::conditions;
use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::templates;

pub(crate) const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";
pub(crate) const MESSAGE: &str = "coalesce(message_i18n ->> $1, message_i18n ->> 'it', (select value from jsonb_each_text(message_i18n) limit 1), '')";
#[derive(Serialize, utoipa::ToSchema)]
pub struct Finding {
    pub check_id: Uuid,
    pub name: String,
    pub severity: String,
    pub message: String,
}

pub(crate) fn message(source: &str, params: &Value, fallback: &str) -> String {
    if source.trim().is_empty() {
        return fallback.to_owned();
    }
    templates::render(source, &json!({ "params": params })).unwrap_or_else(|_| fallback.to_owned())
}

struct Active {
    id: Uuid,
    name: String,
    condition: Value,
    params: Value,
    severity: String,
    message: String,
}

async fn active(locale: &str, operation: Option<&str>) -> Result<Vec<Active>, AppError> {
    // SQL: `enforce_on @> …` sull'array jsonb e ordine per livello con `array_position`
    let rows: Vec<(Uuid, String, Value, Value, String, String)> =
        crate::sql::query_built(&format!(
            "select id, {NAME}, condition, params, severity, {MESSAGE} from consistency_check
         where active and entity = 'person' and ($2::text is null or enforce_on @> jsonb_build_array($2::text))
         order by array_position(array['block', 'approval', 'warn', 'info'], severity), 2"
        ))
        .bind(locale)
        .bind(operation)
        .all()
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, condition, params, severity, message)| Active {
            id,
            name,
            condition,
            params,
            severity,
            message,
        })
        .collect())
}

/// Controlli che scattano su una persona: tutti, o solo quelli di un'operazione.
pub async fn person_findings(
    locale: &str,
    person: Uuid,
    operation: Option<&str>,
) -> Result<Vec<Finding>, AppError> {
    let checks = active(locale, operation).await?;
    if checks.is_empty() {
        return Ok(vec![]);
    }
    let today = crate::tenancy::today().await?;
    let facts = conditions::person_facts(person, today).await?;
    Ok(checks
        .into_iter()
        .filter(|c| {
            conditions::bind_params(&c.condition, &c.params)
                .is_ok_and(|bound| conditions::evaluate(&bound, &facts))
        })
        .map(|c| Finding {
            check_id: c.id,
            message: message(&c.message, &c.params, &c.name),
            name: c.name,
            severity: c.severity,
        })
        .collect())
}

/// Da chiamare in ogni operazione elencata in `enforce_on` (presenze, convocazioni…): un controllo
/// a `block` ferma l'operazione, gli altri tornano come avvisi da mostrare.
pub async fn enforce(
    locale: &str,
    person: Uuid,
    operation: &str,
) -> Result<Vec<Finding>, AppError> {
    let findings = person_findings(locale, person, Some(operation)).await?;
    if let Some(block) = findings.iter().find(|f| f.severity == "block") {
        return Err(AppError::CheckBlocked(block.message.clone()));
    }
    Ok(findings)
}
