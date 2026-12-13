//! Regole di prezzo dell'ente: elenco, catalogo dei campi, anteprima, salvataggio ed eliminazione.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;

use crate::actions::conditions;
use crate::actions::price_rules::{check_effect, full_catalog};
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

/// Codice, nome, condizione ed effetto di una regola, contro il catalogo dei campi.
pub(crate) async fn validate(locale: &str, r: &PriceRule) -> Result<(), AppError> {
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
