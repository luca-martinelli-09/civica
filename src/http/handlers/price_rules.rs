//! Regole di prezzo dell'ente: elenco, catalogo dei campi, anteprima, salvataggio ed eliminazione.

use crate::http::Valid;
use crate::sql::Fetch as _;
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
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
pub struct PriceRule {
    pub code: String,
    pub name: String,
    #[schema(value_type = Object)]
    pub condition: Value,
    #[schema(value_type = Object)]
    pub effect: Value,
    #[serde(default = "crate::support::yes")]
    pub combinable: bool,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
}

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
    // SQL: upsert che fonde il nome nel jsonb delle lingue
    crate::sql::query(
        "insert into price_rule (code, name_i18n, condition, effect, combinable, priority, valid_from, valid_to, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7, $8, $9, $10)
         on conflict (tenant_id, code) do update
         set name_i18n = price_rule.name_i18n || excluded.name_i18n, condition = excluded.condition,
             effect = excluded.effect, combinable = excluded.combinable, priority = excluded.priority,
             valid_from = excluded.valid_from, valid_to = excluded.valid_to, active = excluded.active",
    )
    .bind(&r.code)
    .bind(locale)
    .bind(r.name.trim())
    .bind(&r.condition)
    .bind(&r.effect)
    .bind(r.combinable)
    .bind(r.priority)
    .bind(r.valid_from.map(to_naive))
    .bind(r.valid_to.map(to_naive))
    .bind(r.active).exec()
    .await
    .map_err(|_| AppError::PriceInvalid("date di validità".into()))?;
    Ok(())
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
    // SQL: righe di listino e scelte a pagamento come array (`array` di una `union all`)
    let rows: Vec<(Uuid, String, String, NaiveDate, Vec<i64>)> = crate::sql::query(
        "select e.id, p.first_name || ' ' || p.last_name, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it'),
                ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date,
                array(select op.amount_cents from offer_price op
                      where op.tenant_id = e.tenant_id and op.offer_id = e.offer_id and op.mandatory and op.discountable
                        and (op.participant_category is null or op.participant_category = e.participant_category)
                      -- le scelte a pagamento (es. le settimane), scontabili come all'addebito
                      union all
                      select c.price_cents from enrollment_option x
                      join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                      where x.tenant_id = e.tenant_id and x.enrollment_id = e.id and x.removed_at is null
                        and c.price_cents > 0)
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.status not in ('withdrawn', 'rejected', 'transferred', 'waitlisted')
         order by e.created_at desc limit 30",
    )
    .bind(locale).all()
    .await?;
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
