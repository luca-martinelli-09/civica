//! Regole di prezzo (analisi M6, schema dati §5.7): sconti e maggiorazioni con una condizione
//! sulla persona e sull'iscrizione e un effetto (percentuale, importo, scaglioni su un fatto
//! numerico come i fratelli già iscritti), con tetto facoltativo. Si applicano alle voci
//! scontabili quando nascono gli addebiti. Gli sconti non cumulabili vincono solo se convengono
//! più della somma di quelli cumulabili; le maggiorazioni si sommano sempre; mai sotto zero.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::conditions::{self, CatalogField, Facts, Kind};
use crate::error::AppError;
use crate::models;
use crate::sandbox::Sandbox;
use crate::support::time::from_naive;

/// Fatti dell'iscrizione, oltre a quelli della persona.
pub fn enrollment_fields() -> Vec<CatalogField> {
    [
        ("enrollment.offer", Kind::Text),
        ("enrollment.offer_type", Kind::Text),
        ("enrollment.unit", Kind::Text),
        ("enrollment.category", Kind::Text),
        ("enrollment.date", Kind::Date),
        // familiari già iscritti nella stessa entità e stagione: altri minori degli stessi tutori o
        // chi ha la stessa residenza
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

pub(crate) async fn full_catalog(locale: &str) -> Result<Vec<CatalogField>, AppError> {
    let mut fields = conditions::catalog(locale).await?;
    fields.extend(enrollment_fields());
    // quante scelte ha fatto in ogni opzione (es. le settimane del grest), per codice d'opzione
    // SQL: `distinct on` per un'etichetta per codice d'opzione
    let options: Vec<(String, String)> = crate::sql::query(
        "select distinct on (code) code,
                coalesce(label_i18n ->> $1, label_i18n ->> 'it', (select value from jsonb_each_text(label_i18n) limit 1))
         from offer_option order by code, id desc",
    )
    .bind(locale).all()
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
fn formula_env() -> Sandbox {
    let mut sandbox = Sandbox::new(10_000);
    sandbox.env.add_function("max", |a: f64, b: f64| a.max(b));
    sandbox.env.add_function("min", |a: f64, b: f64| a.min(b));
    sandbox
}

const NEGATIVE_HINT: &str = " (per un numero negativo scrivi -(…) o 0 - …)";

/// Una formula si compila e usa solo `base` (listino della voce, centesimi) e i campi del catalogo.
pub(crate) fn check_formula(formula: &str, catalog: &[CatalogField]) -> Result<(), String> {
    if formula.len() > 2000 {
        return Err("formula: troppo lunga".into());
    }
    let env = formula_env();
    let expr = env.compile(formula).map_err(|e| format!("formula: {e}"))?;
    let unknown: Vec<String> = expr
        .undeclared_variables(true)
        .into_iter()
        .filter(|v| v != "base" && !catalog.iter().any(|f| &f.field == v))
        .filter(|v| !env.env.globals().any(|(name, _)| name == v))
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

/// Valore di una formula, in centesimi; `None` se il calcolo fallisce o non dà un numero.
pub(crate) fn eval_formula(formula: &str, base: i64, facts: &Facts) -> Option<i64> {
    let value = eval_raw(formula, base, facts)
        .inspect_err(|e| tracing::warn!("formula di prezzo: {e}"))
        .ok()?;
    value.as_f64().map(|v| v.round() as i64)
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
    let v = formula_env()
        .eval(formula, crate::templates::jinja(&Value::Object(ctx)))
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
    let apply = |s: &Value| match s.get("percent").and_then(crate::support::money::decimal) {
        Some(p) => crate::support::money::percent_of(base, &p),
        None => s.get("amount").and_then(Value::as_i64).unwrap_or(0),
    };
    let raw = match effect.get("tiers") {
        _ if effect.get("formula").is_some() => {
            // senza un risultato resta il prezzo di listino
            eval_formula(effect["formula"].as_str().unwrap_or_default(), base, facts).unwrap_or(0)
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

pub(crate) struct Rule {
    pub code: String,
    pub name: String,
    pub condition: Value,
    pub effect: Value,
    pub combinable: bool,
}

/// Regole attive e valide in un giorno, nell'ordine di priorità.
pub(crate) async fn applicable(locale: &str, day: NaiveDate) -> Result<Vec<Rule>, AppError> {
    Ok(models::PriceRule::query()
        .filter(models::PriceRule::valid_on(from_naive(day)))
        .order_by(models::PriceRule::priority)
        .order_by(models::PriceRule::code)
        .get()
        .await?
        .into_iter()
        .map(|r| Rule {
            name: models::localized(&r.name_i18n, locale).unwrap_or_default(),
            code: r.code,
            condition: r.condition,
            effect: r.effect,
            combinable: r.combinable,
        })
        .collect())
}

/// Persona, offerta, tipo, unità, categoria, familiari, altre iscrizioni, codice promo.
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
pub(crate) async fn enrollment_facts(enrollment: Uuid, day: NaiveDate) -> Result<Facts, AppError> {
    // SQL: familiari e altre iscrizioni nella stessa entità da sottoquery correlate con più join
    let (person, offer, offer_type, unit, category, siblings, others, promo): EnrollmentFactsRow = crate::sql::query(
        "select e.person_id, o.code, t.code, s.code, e.participant_category,
                (select count(distinct we.person_id) from enrollment we
                 join offer wo on wo.tenant_id = we.tenant_id and wo.id = we.offer_id
                 join section ws on ws.tenant_id = wo.tenant_id and ws.id = wo.section_id
                 join person wp on wp.tenant_id = we.tenant_id and wp.id = we.person_id
                 where we.person_id <> e.person_id and we.created_at < e.created_at
                   and we.status not in ('withdrawn', 'rejected', 'transferred', 'waitlisted')
                   and wo.season_id is not distinct from o.season_id and ws.legal_entity_id = s.legal_entity_id
                   and (exists (select 1 from guardianship g join guardianship w on w.tenant_id = g.tenant_id and w.guardian_id = g.guardian_id
                                where g.ward_id = e.person_id and w.ward_id = we.person_id and g.valid_to is null and w.valid_to is null)
                        -- stessa residenza: CAP e via col civico, senza badare a maiuscole, punteggiatura e «via» iniziale
                        or (p.street ~ '[0-9]' and wp.postal_code = p.postal_code
                            and regexp_replace(trim(regexp_replace(lower(wp.street), '[^[:alnum:]]+', ' ', 'g')), '^via ', '')
                              = regexp_replace(trim(regexp_replace(lower(p.street), '[^[:alnum:]]+', ' ', 'g')), '^via ', '')))),
                (select count(*) from enrollment pe
                 join offer po on po.tenant_id = pe.tenant_id and po.id = pe.offer_id
                 join section ps on ps.tenant_id = po.tenant_id and ps.id = po.section_id
                 where pe.person_id = e.person_id and pe.id <> e.id and pe.created_at < e.created_at
                   and pe.status not in ('withdrawn', 'rejected', 'transferred', 'waitlisted')
                   and ps.legal_entity_id = s.legal_entity_id),
                e.promo_code
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
         left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where e.id = $1",
    )
    .bind(enrollment).one()
    .await?;
    let mut facts = conditions::person_facts(person, day).await?;
    facts.insert("enrollment.offer".into(), json!(offer));
    facts.insert("enrollment.offer_type".into(), json!(offer_type));
    facts.insert("enrollment.unit".into(), json!(unit));
    facts.insert("enrollment.category".into(), json!(category));
    facts.insert("enrollment.date".into(), json!(day.to_string()));
    facts.insert("enrollment.siblings".into(), json!(siblings));
    facts.insert("enrollment.person_enrollments".into(), json!(others));
    facts.insert("enrollment.promo_code".into(), json!(promo));
    // SQL: scelte per opzione con `left join` filtrati nella condizione e `group by`
    let counts: Vec<(String, i64)> = crate::sql::query(
        "select oo.code, count(x.enrollment_id)
         from enrollment e
         join offer_option oo on oo.tenant_id = e.tenant_id and oo.offer_id = e.offer_id
         left join offer_option_choice c on c.tenant_id = oo.tenant_id and c.offer_option_id = oo.id
         left join enrollment_option x on x.tenant_id = c.tenant_id and x.offer_option_choice_id = c.id
                                     and x.enrollment_id = e.id and x.removed_at is null
         where e.id = $1
         group by oo.code",
    )
    .bind(enrollment).all()
    .await?;
    for (code, n) in counts {
        facts.insert(format!("enrollment.choices.{code}"), json!(n));
    }
    Ok(facts)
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
