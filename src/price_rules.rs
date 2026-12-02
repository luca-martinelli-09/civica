//! Regole di prezzo (analisi M6, schema dati §5.7): sconti e maggiorazioni con una condizione
//! sulla persona e sull'iscrizione e un effetto (percentuale, importo, scaglioni su un fatto
//! numerico come i fratelli già iscritti), con tetto facoltativo. Si applicano alle voci
//! scontabili quando nascono gli addebiti. Gli sconti non cumulabili vincono solo se convengono
//! più della somma di quelli cumulabili; le maggiorazioni si sommano sempre; mai sotto zero.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::conditions::{self, CatalogField, Facts, Kind};
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PERSON_READ, RATE_FORMULA};

/// Fatti dell'iscrizione, oltre a quelli della persona.
pub fn enrollment_fields() -> Vec<CatalogField> {
    [
        ("enrollment.offer", Kind::Text),
        ("enrollment.offer_type", Kind::Text),
        ("enrollment.unit", Kind::Text),
        ("enrollment.category", Kind::Text),
        ("enrollment.date", Kind::Date),
        // fratelli (altri minori degli stessi tutori) già iscritti nella stessa entità
        ("enrollment.siblings", Kind::Number),
        // altre iscrizioni vive della persona nella stessa entità, fatte prima
        ("enrollment.person_enrollments", Kind::Number),
        // codice promo scritto all'iscrizione, in maiuscolo
        ("enrollment.promo_code", Kind::Text),
    ]
    .into_iter()
    .map(|(f, kind)| CatalogField {
        field: f.into(),
        kind,
        param: None,
        label: None,
    })
    .collect()
}

async fn full_catalog(
    conn: &mut PgConnection,
    locale: &str,
) -> Result<Vec<CatalogField>, AppError> {
    let mut fields = conditions::catalog(conn, locale).await?;
    fields.extend(enrollment_fields());
    // quante scelte ha fatto in ogni opzione (es. le settimane del grest), per codice d'opzione
    let options: Vec<(String, String)> = sqlx::query_as(
        "select distinct on (code) code,
                coalesce(label_i18n ->> $1, label_i18n ->> 'it', (select value from jsonb_each_text(label_i18n) limit 1))
         from offer_option order by code, id desc",
    )
    .bind(locale)
    .fetch_all(&mut *conn)
    .await?;
    fields.extend(options.into_iter().map(|(code, label)| CatalogField {
        field: format!("enrollment.choices.{code}"),
        kind: Kind::Number,
        param: None,
        label: Some(label),
    }));
    Ok(fields)
}

/// Ambiente delle formule di prezzo: niente modelli da caricare, passi limitati, `max` e `min`.
fn formula_env() -> minijinja::Environment<'static> {
    let mut env = minijinja::Environment::new();
    env.set_fuel(Some(10_000));
    env.add_function("max", |a: f64, b: f64| a.max(b));
    env.add_function("min", |a: f64, b: f64| a.min(b));
    env
}

const NEGATIVE_HINT: &str = " (per un numero negativo scrivi -(…) o 0 - …)";

/// Una formula si compila e usa solo `base` (listino della voce, centesimi) e i campi del catalogo.
pub(crate) fn check_formula(formula: &str, catalog: &[CatalogField]) -> Result<(), String> {
    let env = formula_env();
    let expr = env
        .compile_expression(formula)
        .map_err(|e| format!("formula: {e}"))?;
    let unknown: Vec<String> = expr
        .undeclared_variables(true)
        .into_iter()
        .filter(|v| v != "base" && !catalog.iter().any(|f| &f.field == v))
        .filter(|v| !env.globals().any(|(name, _)| name == v))
        .collect();
    if !unknown.is_empty() {
        // `-enrollment.siblings` nega l'oggetto `enrollment` per la precedenza di Jinja
        let negated = unknown.iter().any(|v| {
            catalog
                .iter()
                .any(|f| f.field.starts_with(&format!("{v}.")))
        });
        return Err(format!(
            "formula: campi sconosciuti {}{}",
            unknown.join(", "),
            if negated { NEGATIVE_HINT } else { "" }
        ));
    }
    // una prova su valori d'esempio: gli errori di calcolo emergono qui, non come zero sul prezzo
    let sample: Facts = catalog
        .iter()
        .map(|f| {
            let v = match f.kind {
                Kind::Number => json!(1),
                Kind::Bool => json!(false),
                Kind::Date => json!("2026-01-01"),
                Kind::Text => json!(""),
                Kind::TextList => json!([]),
            };
            (f.field.clone(), v)
        })
        .collect();
    match eval_raw(formula, 10_000, &sample) {
        Ok(v) if v.as_f64().is_some() => Ok(()),
        Ok(_) => Err("formula: il risultato non è un numero".into()),
        Err(e) => Err(format!("formula: {e}{NEGATIVE_HINT}")),
    }
}

/// Valore di una formula, in centesimi; un errore durante il calcolo vale zero.
pub(crate) fn eval_formula(formula: &str, base: i64, facts: &Facts) -> i64 {
    eval_raw(formula, base, facts)
        .ok()
        .and_then(|v| v.as_f64())
        .map_or(0, |v| v.round() as i64)
}

/// I fatti `persona.campo` come oggetti annidati, come li scrivono formule e regole.
pub(crate) fn nested(facts: &Facts) -> serde_json::Map<String, Value> {
    let mut ctx = serde_json::Map::new();
    for (key, value) in facts {
        let mut node = &mut ctx;
        let mut parts = key.split('.').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                node.insert(part.into(), value.clone());
            } else {
                node = node
                    .entry(part)
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .expect("solo oggetti lungo il percorso");
            }
        }
    }
    ctx
}

fn eval_raw(formula: &str, base: i64, facts: &Facts) -> Result<Value, String> {
    let mut ctx = nested(facts);
    ctx.insert("base".into(), json!(base));
    let env = formula_env();
    let v = env
        .compile_expression(formula)
        .and_then(|e| e.eval(crate::templates::jinja(&Value::Object(ctx))))
        .map_err(|e| e.to_string())?;
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// Effetto valido: `{percent}`, `{amount}` (centesimi, negativo = sconto),
/// `{tiers: {by, steps: [{from, percent|amount}]}}` o `{formula}` (permesso `rate.formula`), con
/// `max` facoltativo (centesimi).
pub fn check_effect(effect: &Value, catalog: &[CatalogField]) -> Result<(), String> {
    if let Some(formula) = effect.get("formula") {
        check_formula(formula.as_str().unwrap_or_default(), catalog)?;
    } else {
        check_steps(effect, catalog)?;
    }
    if effect
        .get("max")
        .is_some_and(|m| m.as_i64().is_none_or(|m| m <= 0))
    {
        return Err("tetto: un importo positivo in centesimi".into());
    }
    Ok(())
}

fn check_steps(effect: &Value, catalog: &[CatalogField]) -> Result<(), String> {
    let step_ok = |s: &Value| {
        s.get("percent")
            .and_then(Value::as_f64)
            .is_some_and(|p| (-100.0..=1000.0).contains(&p))
            ^ s.get("amount").and_then(Value::as_i64).is_some()
    };
    let ok = match effect.get("tiers") {
        Some(t) => {
            let by = t.get("by").and_then(Value::as_str).unwrap_or_default();
            let numeric = catalog
                .iter()
                .any(|f| f.field == by && f.kind == Kind::Number);
            let steps = t.get("steps").and_then(Value::as_array);
            numeric
                && steps.is_some_and(|s| {
                    !s.is_empty()
                        && s.iter()
                            .all(|x| x.get("from").and_then(Value::as_i64).is_some() && step_ok(x))
                })
        }
        None => step_ok(effect),
    };
    if !ok {
        return Err("effetto: percentuale o importo, oppure scaglioni su un campo numerico".into());
    }
    Ok(())
}

/// Variazione (centesimi, negativa = sconto) dell'effetto su un importo.
pub fn delta(effect: &Value, base: i64, facts: &Facts) -> i64 {
    let apply = |s: &Value| match s.get("percent").and_then(Value::as_f64) {
        Some(p) => (base as f64 * p / 100.0).round() as i64,
        None => s.get("amount").and_then(Value::as_i64).unwrap_or(0),
    };
    let raw = match effect.get("tiers") {
        _ if effect.get("formula").is_some() => {
            eval_formula(effect["formula"].as_str().unwrap_or_default(), base, facts)
        }
        Some(t) => {
            let by = t.get("by").and_then(Value::as_str).unwrap_or_default();
            let value = facts.get(by).and_then(Value::as_i64).unwrap_or(0);
            t.get("steps")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|s| {
                    s.get("from")
                        .and_then(Value::as_i64)
                        .is_some_and(|f| f <= value)
                })
                .max_by_key(|s| s.get("from").and_then(Value::as_i64))
                .map_or(0, apply)
        }
        None => apply(effect),
    };
    match effect.get("max").and_then(Value::as_i64) {
        Some(max) => raw.clamp(-max, max),
        None => raw,
    }
}

/// Le variazioni che valgono davvero, su un importo: (codice, nome, variazione).
pub fn combine(
    base: i64,
    candidates: &[(String, String, i64, bool)],
) -> Vec<(String, String, i64)> {
    let mut out: Vec<(String, String, i64)> = candidates
        .iter()
        .filter(|c| c.2 > 0)
        .map(|c| (c.0.clone(), c.1.clone(), c.2))
        .collect();
    let together: Vec<&(String, String, i64, bool)> =
        candidates.iter().filter(|c| c.2 < 0 && c.3).collect();
    let together_sum: i64 = together.iter().map(|c| c.2).sum();
    let alone = candidates
        .iter()
        .filter(|c| c.2 < 0 && !c.3)
        .min_by_key(|c| c.2);
    match alone {
        // il più conveniente per chi paga: lo sconto da solo o la somma degli altri
        Some(a) if a.2 < together_sum => out.push((a.0.clone(), a.1.clone(), a.2)),
        _ => out.extend(together.iter().map(|c| (c.0.clone(), c.1.clone(), c.2))),
    }
    // mai sotto zero: l'ultimo sconto si riduce quanto serve
    let total: i64 = base + out.iter().map(|o| o.2).sum::<i64>();
    if total < 0
        && let Some(last) = out.iter_mut().rev().find(|o| o.2 < 0)
    {
        last.2 -= total;
    }
    out.retain(|o| o.2 != 0);
    out
}

#[derive(sqlx::FromRow)]
pub(crate) struct Rule {
    pub code: String,
    pub name: String,
    pub condition: Value,
    pub effect: Value,
    pub combinable: bool,
}

/// Regole attive e valide in un giorno, nell'ordine di priorità.
pub(crate) async fn applicable(
    conn: &mut PgConnection,
    locale: &str,
    day: NaiveDate,
) -> Result<Vec<Rule>, AppError> {
    Ok(sqlx::query_as(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, condition, effect, combinable
         from price_rule
         where active and (valid_from is null or valid_from <= $2) and (valid_to is null or valid_to >= $2)
         order by priority, code",
    )
    .bind(locale)
    .bind(day)
    .fetch_all(conn)
    .await?)
}

/// Persona, offerta, tipo, unità, categoria, fratelli, altre iscrizioni, codice promo.
type EnrollmentFactsRow = (
    Uuid,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    i64,
    i64,
    Option<String>,
);

/// Fatti per le regole di prezzo: la persona più l'iscrizione.
pub(crate) async fn enrollment_facts(
    conn: &mut PgConnection,
    enrollment: Uuid,
    day: NaiveDate,
) -> Result<Facts, AppError> {
    let (person, offer, offer_type, unit, category, siblings, others, promo): EnrollmentFactsRow = sqlx::query_as(
        "select e.person_id, o.code, t.code, s.code, e.participant_category,
                (select count(distinct w.ward_id) from guardianship g
                 join guardianship w on w.tenant_id = g.tenant_id and w.guardian_id = g.guardian_id
                                     and w.ward_id <> e.person_id and w.valid_to is null
                 join enrollment we on we.tenant_id = w.tenant_id and we.person_id = w.ward_id
                                     and we.created_at < e.created_at
                                     and we.status not in ('withdrawn', 'rejected', 'transferred', 'waitlisted')
                 join offer wo on wo.tenant_id = we.tenant_id and wo.id = we.offer_id
                 join section ws on ws.tenant_id = wo.tenant_id and ws.id = wo.section_id
                 where g.ward_id = e.person_id and g.valid_to is null and ws.legal_entity_id = s.legal_entity_id),
                (select count(*) from enrollment pe
                 join offer po on po.tenant_id = pe.tenant_id and po.id = pe.offer_id
                 join section ps on ps.tenant_id = po.tenant_id and ps.id = po.section_id
                 where pe.person_id = e.person_id and pe.id <> e.id and pe.created_at < e.created_at
                   and pe.status not in ('withdrawn', 'rejected', 'transferred', 'waitlisted')
                   and ps.legal_entity_id = s.legal_entity_id),
                e.promo_code
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
         left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where e.id = $1",
    )
    .bind(enrollment)
    .fetch_one(&mut *conn)
    .await?;
    let mut facts = conditions::person_facts(conn, person, day).await?;
    facts.insert("enrollment.offer".into(), json!(offer));
    facts.insert("enrollment.offer_type".into(), json!(offer_type));
    facts.insert("enrollment.unit".into(), json!(unit));
    facts.insert("enrollment.category".into(), json!(category));
    facts.insert("enrollment.date".into(), json!(day.to_string()));
    facts.insert("enrollment.siblings".into(), json!(siblings));
    facts.insert("enrollment.person_enrollments".into(), json!(others));
    facts.insert("enrollment.promo_code".into(), json!(promo));
    let counts: Vec<(String, i64)> = sqlx::query_as(
        "select oo.code, count(x.enrollment_id)
         from enrollment e
         join offer_option oo on oo.tenant_id = e.tenant_id and oo.offer_id = e.offer_id
         left join offer_option_choice c on c.tenant_id = oo.tenant_id and c.offer_option_id = oo.id
         left join enrollment_option x on x.tenant_id = c.tenant_id and x.offer_option_choice_id = c.id
                                     and x.enrollment_id = e.id and x.removed_at is null
         where e.id = $1
         group by oo.code",
    )
    .bind(enrollment)
    .fetch_all(&mut *conn)
    .await?;
    for (code, n) in counts {
        facts.insert(format!("enrollment.choices.{code}"), json!(n));
    }
    Ok(facts)
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PriceRule {
    pub code: String,
    pub name: String,
    #[schema(value_type = Object)]
    pub condition: Value,
    #[schema(value_type = Object)]
    pub effect: Value,
    #[serde(default = "yes")]
    pub combinable: bool,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub valid_from: Option<NaiveDate>,
    #[serde(default)]
    pub valid_to: Option<NaiveDate>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

/// Regole di prezzo dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/price-rules", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<PriceRule>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<PriceRule>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, condition, effect, combinable,
                priority, valid_from, valid_to, active
         from price_rule order by priority, code",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Campi che le condizioni e gli scaglioni delle regole di prezzo possono usare.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/price-rules/catalog", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<CatalogField>)))]
pub async fn catalog(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<CatalogField>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let fields = full_catalog(&mut tx, &current.tenant.default_locale).await?;
    tx.commit().await?;
    Ok(Json(fields))
}

/// Codice, nome, condizione ed effetto di una regola, contro il catalogo dei campi.
async fn validate(conn: &mut PgConnection, locale: &str, r: &PriceRule) -> Result<(), AppError> {
    let ok = !r.code.is_empty()
        && r.code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok || r.name.trim().is_empty() {
        return Err(AppError::PriceInvalid("codice e nome".into()));
    }
    let catalog = full_catalog(conn, locale).await?;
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
pub(crate) async fn save(
    conn: &mut PgConnection,
    locale: &str,
    r: &PriceRule,
) -> Result<(), AppError> {
    validate(conn, locale, r).await?;
    sqlx::query(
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
    .bind(r.valid_from)
    .bind(r.valid_to)
    .bind(r.active)
    .execute(&mut *conn)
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(r): Json<PriceRule>,
) -> Result<Json<Vec<RulePreview>>, AppError> {
    let locale = &current.tenant.default_locale;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    validate(&mut tx, locale, &r).await?;
    let rows: Vec<(Uuid, String, String, NaiveDate, Vec<i64>)> = sqlx::query_as(
        "select e.id, p.first_name || ' ' || p.last_name, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it'),
                e.created_at::date,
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
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    let mut out = vec![];
    for (enrollment_id, person_name, offer_name, enrolled_on, lines) in rows {
        let facts = enrollment_facts(&mut tx, enrollment_id, enrolled_on).await?;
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
    tx.commit().await?;
    Ok(Json(out))
}

/// Nuova regola di prezzo, o modifica di quella con lo stesso codice: vale per gli addebiti futuri.
/// Permesso `offer.manage`.
#[utoipa::path(put, path = "/price-rules", tag = "money", request_body = PriceRule, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid` (con `detail`)")))]
pub async fn put(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(r): Json<PriceRule>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    if r.effect.get("formula").is_some() {
        current.require(&mut tx, RATE_FORMULA).await?;
    }
    save(&mut tx, &current.tenant.default_locale, &r).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Elimina una regola: gli addebiti già creati conservano le loro rettifiche. Permesso `offer.manage`.
#[utoipa::path(delete, path = "/price-rules/{code}", tag = "money", params(("code" = String, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn delete(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    let done = sqlx::query("delete from price_rule where code = $1")
        .bind(&code)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(code: &str, d: i64, combinable: bool) -> (String, String, i64, bool) {
        (code.into(), code.into(), d, combinable)
    }

    #[test]
    fn scaglioni_e_tetto() {
        let effect = json!({"tiers": {"by": "enrollment.siblings",
            "steps": [{"from": 1, "percent": -10}, {"from": 2, "percent": -20}]}});
        let facts = |n: i64| Facts::from([("enrollment.siblings".to_owned(), json!(n))]);
        assert_eq!(
            delta(&effect, 10_000, &facts(0)),
            0,
            "il primo figlio paga pieno"
        );
        assert_eq!(delta(&effect, 10_000, &facts(1)), -1_000);
        assert_eq!(delta(&effect, 10_000, &facts(3)), -2_000);
        assert_eq!(
            delta(&json!({"percent": -50, "max": 3000}), 10_000, &facts(0)),
            -3_000
        );
        assert_eq!(delta(&json!({"amount": 500}), 10_000, &facts(0)), 500);
    }

    #[test]
    fn formula_di_prezzo() {
        let catalog = enrollment_fields();
        let effect = json!({"formula": "-(max(0, enrollment.siblings) * 500) - base * 0.01"});
        assert_eq!(check_effect(&effect, &catalog), Ok(()));
        let facts = Facts::from([("enrollment.siblings".to_owned(), json!(2))]);
        assert_eq!(delta(&effect, 10_000, &facts), -1_100);
        assert!(
            check_effect(&json!({"formula": "person.stipendio * 2"}), &catalog)
                .unwrap_err()
                .contains("person.stipendio")
        );
        assert!(check_effect(&json!({"formula": "1 +"}), &catalog).is_err());
        assert!(
            check_effect(&json!({"formula": "-enrollment.siblings * 500"}), &catalog)
                .unwrap_err()
                .contains("-(…)"),
            "la negazione di Jinja si prende l'oggetto: errore al salvataggio"
        );
        assert_eq!(
            delta(&json!({"formula": "'a' * 2", "max": 300}), 10_000, &facts),
            0,
            "un calcolo che non dà un numero vale zero"
        );
    }

    #[test]
    fn cumulabili_e_non() {
        // la somma dei cumulabili (-15) batte il non cumulabile (-12)
        let out = combine(
            100,
            &[
                rule("a", -10, true),
                rule("b", -5, true),
                rule("c", -12, false),
            ],
        );
        assert_eq!(out.iter().map(|o| o.2).sum::<i64>(), -15);
        // il non cumulabile (-30) batte la somma (-15); la maggiorazione resta
        let out = combine(
            100,
            &[
                rule("a", -10, true),
                rule("b", -5, true),
                rule("c", -30, false),
                rule("d", 7, true),
            ],
        );
        assert_eq!(
            out.iter().map(|o| (o.0.as_str(), o.2)).collect::<Vec<_>>(),
            [("d", 7), ("c", -30)]
        );
        // mai sotto zero
        let out = combine(100, &[rule("a", -80, true), rule("b", -50, true)]);
        assert_eq!(out.iter().map(|o| o.2).sum::<i64>(), -100);
    }
}
