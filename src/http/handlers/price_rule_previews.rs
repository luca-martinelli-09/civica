//! L'anteprima di una regola di prezzo, senza salvarla, sulle ultime iscrizioni vive.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::conditions;
use crate::actions::price_rules::{delta, enrollment_facts};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::price_rules::{PriceRule, validate};
use crate::models::PricePolicy;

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
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<PriceRule>,
) -> laravel::Result<Json<Vec<RulePreview>>> {
    let locale = &current.tenant.default_locale;
    current.authorize(PricePolicy::manage, ()).await?;
    current.require(crate::permissions::PERSON_READ).await?;
    if r.effect.get("formula").is_some() {
        current.require(crate::permissions::RATE_FORMULA).await?;
    }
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
