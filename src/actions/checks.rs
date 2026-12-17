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

/// Da chiamare in ogni operazione di `enforce_on`: un controllo a `block` la ferma, gli altri
/// tornano a chi chiama (`approval` mette in attesa dove c'è un'attesa: iscrizioni e prenotazioni).
pub async fn enforce(person: Uuid, operation: &str) -> Result<Vec<Finding>, AppError> {
    // SQL: la lingua dell'ente, dalla tabella della piattaforma
    let locale: String =
        crate::sql::query("select default_locale from platform.tenant where id = app_tenant()")
            .scalar_one()
            .await?;
    let findings = person_findings(&locale, person, Some(operation)).await?;
    if let Some(block) = findings.iter().find(|f| f.severity == "block") {
        let who = crate::models::Person::find_or_fail(person).await?;
        return Err(AppError::CheckBlocked(format!(
            "{} {}: {}",
            who.first_name, who.last_name, block.message
        )));
    }
    Ok(findings)
}

/// Come `enforce`, per chi non ha un accesso: la persona si ritrova da nome ed email, che chiunque
/// può scrivere, quindi il blocco non dice il motivo.
pub async fn enforce_anonymous(person: Uuid, operation: &str) -> Result<Vec<Finding>, AppError> {
    enforce(person, operation).await.map_err(|e| match e {
        AppError::CheckBlocked(_) => AppError::CheckBlocked(String::new()),
        other => other,
    })
}

/// Le righe del registro di una persona (`register`) e, se risulta presente, la presenza
/// (`attendance`): un'assenza si segna anche a chi non può frequentare.
pub(crate) async fn enforce_attendance(person: Uuid, present: bool) -> Result<(), AppError> {
    enforce(person, "register").await?;
    if present {
        enforce(person, "attendance").await?;
    }
    Ok(())
}

pub(crate) fn needs_approval(findings: &[Finding]) -> bool {
    findings.iter().any(|f| f.severity == "approval")
}
