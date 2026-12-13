//! Regole di prezzo dell'ente: elenco, catalogo dei campi, anteprima, salvataggio ed eliminazione.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::conditions::{self, CatalogField};
use crate::actions::price_rules::{check_effect, delta, enrollment_facts, full_catalog};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PricePolicy};
use crate::permissions::RATE_FORMULA;

pub use crate::actions::data::price_rules::PriceRule;

/// Regole di prezzo dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/price-rules", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<PriceRule>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PriceRule>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = models::PriceRule::query()
        .order_by(models::PriceRule::priority)
        .order_by(models::PriceRule::code)
        .get()
        .await?
        .into_iter()
        .map(|r| PriceRule {
            name: models::localized(&r.name_i18n, locale).unwrap_or_default(),
            code: r.code,
            condition: r.condition,
            effect: r.effect,
            combinable: r.combinable,
            priority: r.priority,
            valid_from: r.valid_from,
            valid_to: r.valid_to,
            active: r.active,
        })
        .collect();
    Ok(Json(rows))
}

/// Campi che le condizioni e gli scaglioni delle regole di prezzo possono usare.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/price-rules/catalog", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<CatalogField>)))]
pub async fn catalog(current: CurrentAccount) -> laravel::Result<Json<Vec<CatalogField>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let fields = full_catalog(&current.tenant.default_locale).await?;
    Ok(Json(fields))
}

/// Codice, nome, condizione ed effetto di una regola, contro il catalogo dei campi.
async fn validate(locale: &str, r: &PriceRule) -> Result<(), AppError> {
    let ok = !r.code.is_empty()
        && r.code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok || r.name.trim().is_empty() {
        return Err(AppError::PriceInvalid("codice e nome".into()));
    }
    let catalog = full_catalog(locale).await?;
    // `{"all": []}` vale per tutti: la regola dipende solo dal suo effetto (es. gli scaglioni)
    let always = r
        .condition
        .get("all")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty);
    if !always {
        conditions::validate(&r.condition, &catalog)
            .map_err(|e| AppError::PriceInvalid(format!("condizione: {} {}", e.path, e.code)))?;
    }
    check_effect(&r.effect, &catalog).map_err(AppError::PriceInvalid)
}

/// Salva una regola (nuova o con lo stesso codice), dopo averne controllato condizione ed effetto.
pub(crate) async fn save(locale: &str, r: &PriceRule) -> Result<(), AppError> {
    validate(locale, r).await?;
    crate::actions::data::price_rules::upsert(locale, r).await
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RulePreview {
    pub enrollment_id: Uuid,
    pub person_name: String,
    pub offer_name: String,
    pub enrolled_on: NaiveDate,
    /// La condizione vale per questa iscrizione.
    pub matches: bool,
    /// Listino scontabile dell'iscrizione.
    pub base_cents: i64,
    /// Effetto della sola regola sul listino scontabile (negativo = sconto).
    pub delta_cents: i64,
}

/// Prova una regola, senza salvarla, sulle ultime 30 iscrizioni vive: a chi si applica e di quanto
/// cambierebbe il listino scontabile, da sola. Permesso `offer.manage`.
#[utoipa::path(post, path = "/price-rules/preview", tag = "money", request_body = PriceRule,
    security(("session" = [])),
    responses((status = 200, body = Vec<RulePreview>), (status = 400, body = ErrorBody, description = "`price.invalid` (con `detail`)")))]
pub async fn preview(
    current: CurrentAccount,
    Valid(r): Valid<PriceRule>,
) -> laravel::Result<Json<Vec<RulePreview>>> {
    let locale = &current.tenant.default_locale;
    current.authorize(PricePolicy::manage, ()).await?;
    validate(locale, &r).await?;
    let rows = crate::actions::data::price_rules::recent_enrollments(locale).await?;
    let mut out = vec![];
    for (enrollment_id, person_name, offer_name, enrolled_on, lines) in rows {
        let facts = enrollment_facts(enrollment_id, enrolled_on).await?;
        let matches = conditions::evaluate(&r.condition, &facts);
        out.push(RulePreview {
            enrollment_id,
            person_name,
            offer_name,
            enrolled_on,
            matches,
            base_cents: lines.iter().sum(),
            delta_cents: if matches {
                lines.iter().map(|l| delta(&r.effect, *l, &facts)).sum()
            } else {
                0
            },
        });
    }
    Ok(Json(out))
}

/// Nuova regola di prezzo, o modifica di quella con lo stesso codice: vale per gli addebiti futuri.
/// Permesso `offer.manage`.
#[utoipa::path(put, path = "/price-rules", tag = "money", request_body = PriceRule, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid` (con `detail`)")))]
pub async fn update(
    current: CurrentAccount,
    Valid(r): Valid<PriceRule>,
) -> laravel::Result<NoContent> {
    current.authorize(PricePolicy::manage, ()).await?;
    if r.effect.get("formula").is_some() {
        current.require(RATE_FORMULA).await?;
    }
    save(&current.tenant.default_locale, &r).await?;
    Ok(NoContent)
}

/// Elimina una regola: gli addebiti già creati conservano le loro rettifiche. Permesso `offer.manage`.
#[utoipa::path(delete, path = "/price-rules/{code}", tag = "money", params(("code" = String, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(code): Params<String>,
) -> laravel::Result<NoContent> {
    current.authorize(PricePolicy::manage, ()).await?;
    let done = models::PriceRule::query()
        .filter(models::PriceRule::code.eq(&code))
        .delete()
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
